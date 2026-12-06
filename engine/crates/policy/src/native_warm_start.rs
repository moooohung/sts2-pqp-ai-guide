use super::*;
#[path="native_source_packed.rs"]
mod source_packed;

/// Index of `name` in a manifest registry's ids (wire order), checked canonical.
fn registry_names(registry:&serde_json::Value)->Result<Vec<String>,String> {
    let ids=registry["ids"].as_array().ok_or("invalid source registry ids")?;
    ids.iter().enumerate().map(|(index,id)| {
        if id["wire"].as_u64()!=Some(index as u64+1) {return Err("noncanonical source registry".to_owned());}
        id["name"].as_str().map(str::to_owned).ok_or_else(||"invalid source content name".to_owned())
    }).collect()
}

fn remap_relation_types(old_types:&[f32],old_relations:&[&str],relation_names:&[&str],hidden:usize,
    mut types:Vec<f32>)->Result<Vec<f32>,String> {
    types[..hidden].copy_from_slice(&old_types[..hidden]);
    for (old,relation) in old_relations.iter().enumerate() {
        let new=relation_names.iter().position(|n|n==relation).ok_or_else(||format!("relation {relation} was removed"))?;
        for (from,to) in [(old+1,new+1),(old+1+old_relations.len(),new+1+Relation::COUNT)] {
            types[to*hidden..][..hidden].copy_from_slice(&old_types[from*hidden..][..hidden]);
        }
    }
    Ok(types)
}

fn remap_relation_gates(old_gates:&[f32],old_relations:&[&str],relation_names:&[&str])->Result<Vec<f32>,String> {
    let mut gates=vec![0.;2*Relation::COUNT+1];
    gates[0]=old_gates[0];
    for (old,relation) in old_relations.iter().enumerate() {
        let new=relation_names.iter().position(|n|n==relation).ok_or_else(||format!("relation {relation} was removed"))?;
        gates[new+1]=old_gates[old+1];
        gates[new+1+Relation::COUNT]=old_gates[old+1+old_relations.len()];
    }
    Ok(gates)
}

fn init_source_v7_shapes(manifest:&serde_json::Value,hidden:usize,joint:bool,device:&Device)
    ->Result<(NativePolicy,Vec<Vec<String>>,Vec<String>,Vec<String>),Box<dyn std::error::Error>> {
    if manifest!=manifest::pre_0113_v7_manifest() && manifest!=manifest::v7_01131_manifest()
        && manifest!=manifest::v7_0114_manifest() {
        return Err("source manifest is not a frozen pre-0.113, 0.113.1 or pre-Dread 0.114 v7 vocabulary".into());
    }
    let schema=NativePolicy::authenticated_source_schema(manifest)?;
    if schema["numeric_lanes"].as_u64()!=Some(NUMERIC_LANES as u64)
        || schema["id_lanes"].as_u64()!=Some(ID_LANES as u64) {
        return Err("source numeric/ID lanes differ".into());
    }
    let registries=manifest["registries"].as_array().ok_or("missing source registries")?;
    let old_flags:Vec<String>=schema["flags"].as_array().ok_or("missing source flags")?.iter()
        .map(|f|f.as_str().map(str::to_owned).ok_or("invalid source flag")).collect::<Result<_,_>>()?;
    let old_relations:Vec<String>=schema["relations"].as_array().ok_or("missing source relations")?.iter()
        .map(|f|f.as_str().map(str::to_owned).ok_or("invalid source relation")).collect::<Result<_,_>>()?;
    let width=crate::native_batch::embedding_width();
    let old_width=registries.iter().filter_map(|r|r["embedding_width"].as_u64()).max().ok_or("missing source width")? as usize;
    if old_width!=width {return Err("source embedding width differs".into());}
    let names=registries.iter().map(registry_names).collect::<Result<Vec<_>,_>>()?;
    let old_rows=1+names.iter().map(Vec::len).sum::<usize>();
    let mut source=if joint {NativePolicy::init_joint_v2(hidden,device)}else{NativePolicy::init_v2(hidden,device)};
    source.embedding=EmbeddingConfig::new(old_rows,width).init(device);
    source.encoder=LinearConfig::new(width+NUMERIC_LANES*4+old_flags.len()*2+NUMERIC_LANES*4,hidden).init(device);
    source.v2.as_mut().unwrap().children.types=EmbeddingConfig::new(2*old_relations.len()+1,hidden).init(device);
    let desc=source.descriptors.as_mut().ok_or("missing v7 descriptor policy")?;
    desc.links=relations::LinkAggregation::init_sized(old_relations.len(),hidden,0.,device);
    desc.children2.types=EmbeddingConfig::new(2*old_relations.len()+1,hidden).init(device);
    desc.links2=relations::LinkAggregation::init_sized(old_relations.len(),hidden,1.,device);
    Ok((source,names,old_flags,old_relations))
}

/// Evaluates an unmigrated pre-0.113 policy v7/v8 checkpoint directly in its original shapes
/// (3493 embedding rows, 36 flags, 11 relations, 0.111 descriptor atom bag) on 0.113 states
/// whose tokens existed in 0.111.
pub struct SourceV7Scorer {
    cpu:CpuPolicy,
    cur_offsets:Vec<usize>,
    row_lookup:Vec<i32>,
    old_relations:usize,
    new_flags_mask:u64,
    changed_model_rows:std::collections::HashSet<usize>,
    bag_rows:Vec<(usize,usize,f32)>,
}
impl SourceV7Scorer {
    pub fn compare_packed(&self,path:&std::path::Path,migrated:&NativePolicy,
        inputs:&[&NativeDecision],device:&Device)->Result<serde_json::Value,Box<dyn std::error::Error>> {
        source_packed::compare(self,path,migrated,inputs,device)
    }
    pub fn load(path:&std::path::Path,manifest:&serde_json::Value,hidden:usize,joint:bool)
        ->Result<Self,Box<dyn std::error::Error>> {
        let device=Device::flex();
        if manifest!=manifest::pre_0113_v7_manifest() {
            return Err("the source scorer reads the frozen pre-0.113 v7 vocabulary only".into());
        }
        let (source,names,old_flags,old_relations)=init_source_v7_shapes(manifest,hidden,joint,&device)?;
        let source=source.try_load_record(burn::store::ModuleRecord::load(path)?)?;
        let registries=manifest["registries"].as_array().ok_or("missing source registries")?;
        let width=crate::native_batch::embedding_width();
        let old_table=source.embedding.weight.val().into_data().try_to_vec::<f32>()?;
        let old_rows=old_table.len()/width;
        let mut cur_offsets=Vec::with_capacity(REGISTRIES.len());
        let mut off=0;
        for r in REGISTRIES {cur_offsets.push(off);off+=r.count;}
        let mut row_lookup=vec![0i32;crate::native_batch::table_rows()];
        let mut old_token_row=std::collections::HashMap::<(&str,&str),usize>::new();
        let mut old_offset=0;
        for (registry,reg_names) in registries.iter().zip(&names) {
            let reg_name=registry["name"].as_str().ok_or("invalid source registry name")?;
            let current=REGISTRIES.iter().find(|r|r.name==reg_name)
                .ok_or_else(||format!("missing current registry {reg_name}"))?;
            let cur_offset=cur_offsets[current.namespace as usize-1];
            for (index,name) in reg_names.iter().enumerate() {
                let old_row=old_offset+index+1;
                old_token_row.insert((reg_name,name.as_str()),old_row);
                if let Some(cur_idx)=manifest::resolve_0113_vocabulary_index(current.name,name,current.names)? {
                    row_lookup[cur_offset+cur_idx+1]=old_row as i32;
                }
            }
            old_offset+=reg_names.len();
        }
        let frozen:serde_json::Value=serde_json::from_str(include_str!("native_v7_0111_descriptors.json"))?;
        if frozen["capture"]!=manifest["original_dll_capture"] {
            return Err("source descriptor capture differs from frozen v7 manifest".into());
        }
        let source_models=frozen["models"].as_object().ok_or("invalid source descriptor models")?;
        let current_snapshot:serde_json::Value=serde_json::from_str(DESCRIPTORS_JSON)?;
        let mut changed_model_rows=std::collections::HashSet::new();
        let mut bag_rows=Vec::new();
        old_offset=0;
        for (registry,reg_names) in registries.iter().zip(&names) {
            let reg_name=registry["name"].as_str().unwrap();
            let current=REGISTRIES.iter().find(|r|r.name==reg_name).unwrap();
            let cur_offset=cur_offsets[current.namespace as usize-1];
            for (index,name) in reg_names.iter().enumerate() {
                let old_row=old_offset+index+1;
                let cur_idx=manifest::resolve_0113_vocabulary_index(current.name,name,current.names)?;
                let key=format!("{reg_name}.{name}");
                let original_model=source_models.get(&key);
                let atom_rows:Vec<usize>=if let Some(model)=original_model {
                    model["atoms"].as_array().ok_or("invalid atom list")?.iter().map(|entry| {
                        let s=entry.as_str().ok_or("invalid atom string")?;
                        let (ar,an)=s.split_once("::").ok_or("invalid atom key")?;
                        old_token_row.get(&(ar,an)).copied().ok_or_else(||format!("missing old atom {s}"))
                    }).collect::<Result<_,_>>()?
                } else {Vec::new()};
                if let Some(ci)=cur_idx {
                    let cid=ContentId {namespace:current.namespace,value:(ci+1) as u16};
                    let mut current_atoms=sts2_native_obs::atoms(cid).iter().map(|atom| {
                        let cur_atom=cur_offsets[atom.namespace as usize-1]+atom.value as usize;
                        row_lookup[cur_atom] as usize
                    }).collect::<Vec<_>>();
                    let mut original_atoms=atom_rows.clone();
                    current_atoms.sort_unstable();
                    original_atoms.sort_unstable();
                    let current_key=format!("{reg_name}.{}",current.names[ci]);
                    let current_model=&current_snapshot["models"][&current_key];
                    let changed_semantics=original_model.is_some_and(|old|
                        old["links"]!=current_model["links"] ||
                        old["turn_end_in_hand"]!=current_model["turn_end_in_hand"]);
                    if current_atoms!=original_atoms || changed_semantics {
                        changed_model_rows.insert(cur_offset+ci+1);
                    }
                }
                if !atom_rows.is_empty() {
                    let weight=1./(atom_rows.len() as f32).sqrt();
                    for atom_row in atom_rows {bag_rows.push((old_row,atom_row,weight));}
                }
            }
            old_offset+=reg_names.len();
        }
        assert_eq!(old_offset+1,old_rows);
        let models=bag_rows.iter().map(|&(model,_,_)|model as i32).collect::<Vec<_>>();
        let atoms=bag_rows.iter().map(|&(_,atom,_)|atom as i32).collect::<Vec<_>>();
        let weights=bag_rows.iter().map(|&(_,_,weight)|weight).collect::<Vec<_>>();
        // Match CpuPolicy's scalar accumulation; packed reductions round differently.
        let gathered=descriptors::cpu_descriptor_table(&old_table,old_rows,width,&models,&atoms,&weights);
        let mut flag_bits=Vec::with_capacity(old_flags.len());
        let mut known_mask=0u64;
        for flag in &old_flags {
            let f=Flag::ALL.iter().find(|x|format!("{x:?}")==*flag)
                .ok_or_else(||format!("missing old flag {flag}"))?;
            flag_bits.push(f.bit());
            known_mask|=f.bit();
        }
        let new_flags_mask=VALID_FLAGS & !known_mask;
        let cpu=CpuPolicy::from_source_v7(&source,gathered,super::cpu::SourceV7CpuLayout {
            row_lookup:row_lookup.clone(),flag_bits});
        Ok(Self {cpu,cur_offsets,row_lookup,old_relations:old_relations.len(),new_flags_mask,changed_model_rows,bag_rows})
    }
    fn check_decision(&self,d:&NativeDecision,changed:&mut bool)->bool {
        let check_feature=|f:&Features,changed:&mut bool|->bool {
            if f.present & self.new_flags_mask != 0 {return false;}
            for id in &f.ids {
                if id.value==0 {continue;}
                let cur_row=self.cur_offsets[id.namespace as usize-1]+id.value as usize;
                if self.row_lookup[cur_row]<=0 {return false;}
                if self.changed_model_rows.contains(&cur_row) {*changed=true;}
            }
            true
        };
        for f in d.rows.iter().chain(&d.candidates) {
            if !check_feature(f,changed) {return false;}
        }
        if d.relations.iter().chain(&d.links).any(|&[_,_,kind]|kind>self.old_relations) {
            return false;
        }
        if let Some(stream)=&d.streamed {
            for chunk in &stream.rows {if !self.check_decision(chunk,changed) {return false;}}
            for edge in &stream.edges {if !self.check_decision(&edge.input,changed) {return false;}}
        }
        true
    }
    /// Returns `None` if `d` contains any token, flag or relation absent from 0.111; otherwise
    /// returns `Some((has_changed_descriptor_model, value))` and fills `w.logits` / `w.logp`.
    pub fn classify_and_score(&self,d:&NativeDecision,w:&mut CpuWorkspace)->Option<(bool,f32)> {
        let changed=self.classification(d)?;
        let value=self.cpu.forward(d,w);
        Some((changed,value))
    }
    pub fn classification(&self,d:&NativeDecision)->Option<bool> {
        let mut changed=false;
        if !self.check_decision(d,&mut changed) {return None;}
        if let Some(old)=d.legacy_projection() {
            if !self.check_decision(old,&mut changed) {return None;}
        }
        Some(changed)
    }
}

impl NativePolicy {
    /// Policy v7/v8 (0.111 vocabulary) → v7/v8 (0.113 vocabulary), docs/sim_0113_port.md §D item 8.
    /// Authenticates `manifest`, loads the source record into its exact 0.111 shapes, copies
    /// embeddings by `(registry, name)` with the shipped item-2 rename table and item-3 drops
    /// (new rows use the normal fresh initializer), copies flag column pairs by name (`DestroyAfterImpaled` starts
    /// at zero) while preserving the trailing v7 numeric-lane block, and remaps forward/reverse
    /// relation rows across `children`, `links`, `children2` and `links2` (`Impales` gates = 0).
    ///
    /// Given the frozen 0.113.1 manifest it is the 0.113.1 → 0.114.0 migration
    /// (docs/sim_0114_port.md §D): every kept name keeps its row, the 0.114 table's dropped names
    /// and `DestroyAfterImpaled` columns are discarded, and its added names (Optimism, Twin Shot,
    /// ...) use the fresh initializer; Rapid Shot keeps its own row.
    pub fn load_vocabulary_migration(path:&std::path::Path,manifest:&serde_json::Value,hidden:usize,
        joint:bool,device:&Device)->Result<Self,Box<dyn std::error::Error>> {
        let from_01131=manifest==manifest::v7_01131_manifest() || manifest==manifest::v7_0114_manifest();
        let resolve=if from_01131 {manifest::resolve_0114_vocabulary_index}else{manifest::resolve_0113_vocabulary_index};
        let dropped_flags:Vec<&str>=if from_01131 {
            manifest::vocab_migration_0114()["dropped_flags"].as_array().ok_or("missing dropped flags")?
                .iter().map(|f|f.as_str().ok_or("invalid dropped flag")).collect::<Result<_,_>>()?
        }else{Vec::new()};
        let (source,names,old_flags,old_relations)=init_source_v7_shapes(manifest,hidden,joint,device)?;
        let source=source.try_load_record(burn::store::ModuleRecord::load(path)?)?;
        let registries=manifest["registries"].as_array().ok_or("missing source registries")?;
        let old_flags_ref:Vec<&str>=old_flags.iter().map(String::as_str).collect();
        let old_relations_ref:Vec<&str>=old_relations.iter().map(String::as_str).collect();
        let width=crate::native_batch::embedding_width();
        let rows=crate::native_batch::table_rows();
        let old_table=source.embedding.weight.val().into_data().try_to_vec::<f32>()?;
        let mut table=EmbeddingConfig::new(rows,width).init(device).weight.val()
            .into_data().try_to_vec::<f32>()?;
        table[..width].copy_from_slice(&old_table[..width]);
        let mut old_offset=0;
        for (registry,reg_names) in registries.iter().zip(&names) {
            let reg_name=registry["name"].as_str().ok_or("invalid source registry name")?;
            let mut offset=0;
            let mut matched=false;
            for current in REGISTRIES {
                if reg_name==current.name {
                    matched=true;
                    let mut copied=vec![false;current.count];
                    for (index,name) in reg_names.iter().enumerate() {
                        if let Some(new)=resolve(current.name,name,current.names)? {
                            if copied[new] {
                                return Err(format!("duplicate vocabulary migration target {}::{}",current.name,current.names[new]).into());
                            }
                            copied[new]=true;
                            table[(offset+new+1)*width..][..width]
                                .copy_from_slice(&old_table[(old_offset+index+1)*width..][..width]);
                        }
                    }
                    break;
                }
                offset+=current.count;
            }
            if !matched {return Err(format!("unknown source registry {reg_name}").into());}
            old_offset+=reg_names.len();
        }
        let old_encoder=source.encoder.weight.val().into_data().try_to_vec::<f32>()?;
        let mut encoder=vec![0.;(width+NUMBERS)*hidden];
        encoder[..(width+NUMERIC_LANES*4)*hidden].copy_from_slice(&old_encoder[..(width+NUMERIC_LANES*4)*hidden]);
        for (old,flag) in old_flags_ref.iter().enumerate() {
            if dropped_flags.contains(flag) {continue;}
            let new=Flag::ALL.iter().position(|f|format!("{f:?}")==*flag)
                .ok_or_else(||format!("flag {flag} was removed"))?;
            for channel in 0..2 {
                encoder[(width+NUMERIC_LANES*4+2*new+channel)*hidden..][..hidden]
                    .copy_from_slice(&old_encoder[(width+NUMERIC_LANES*4+2*old+channel)*hidden..][..hidden]);
            }
        }
        let old_fresh=width+NUMERIC_LANES*4+2*old_flags_ref.len();
        let new_fresh=width+NUMERIC_LANES*4+2*Flag::COUNT;
        encoder[new_fresh*hidden..(new_fresh+NUMERIC_LANES*4)*hidden]
            .copy_from_slice(&old_encoder[old_fresh*hidden..(old_fresh+NUMERIC_LANES*4)*hidden]);

        let relation_names=Namespace::Relation.registry().unwrap().names;
        let tensor=|values:Vec<f32>,shape:[usize;2]|Tensor::<2>::from_data(TensorData::new(values,shape),device)
            .set_require_grad(device.is_autodiff());
        let tensor1=|values:Vec<f32>| {
            let len=values.len();
            Tensor::<1>::from_data(TensorData::new(values,[len]),device).set_require_grad(device.is_autodiff())
        };
        let remap_child=|block:&mut relations::ChildAggregation|->Result<(),Box<dyn std::error::Error>> {
            let old=block.types.weight.val().into_data().try_to_vec::<f32>()?;
            let fresh=EmbeddingConfig::new(2*Relation::COUNT+1,hidden).init(device).weight.val()
                .into_data().try_to_vec::<f32>()?;
            let next=remap_relation_types(&old,&old_relations_ref,relation_names,hidden,fresh)?;
            block.types.weight=block.types.weight.clone().map(|_|tensor(next,[2*Relation::COUNT+1,hidden]));
            Ok(())
        };
        let remap_link=|block:&mut relations::LinkAggregation|->Result<(),Box<dyn std::error::Error>> {
            let old_t=block.types.weight.val().into_data().try_to_vec::<f32>()?;
            let fresh=EmbeddingConfig::new(2*Relation::COUNT+1,hidden).init(device).weight.val()
                .into_data().try_to_vec::<f32>()?;
            let next_t=remap_relation_types(&old_t,&old_relations_ref,relation_names,hidden,fresh)?;
            block.types.weight=block.types.weight.clone().map(|_|tensor(next_t,[2*Relation::COUNT+1,hidden]));
            let old_g=block.gates.val().into_data().try_to_vec::<f32>()?;
            let next_g=remap_relation_gates(&old_g,&old_relations_ref,relation_names)?;
            block.gates=block.gates.clone().map(|_|tensor1(next_g));
            Ok(())
        };
        let mut model=source;
        model.embedding.weight=model.embedding.weight.map(|_|tensor(table,[rows,width]));
        model.encoder.weight=model.encoder.weight.map(|_|tensor(encoder,[width+NUMBERS,hidden]));
        remap_child(&mut model.v2.as_mut().unwrap().children)?;
        let desc=model.descriptors.as_mut().ok_or("missing v7 descriptor policy")?;
        remap_link(&mut desc.links)?;
        remap_child(&mut desc.children2)?;
        remap_link(&mut desc.links2)?;
        Ok(model)
    }

    /// Policy v5/v6 (relational) → v7/v8 (descriptors), OBS_FINAL_DESIGN.md §4.4. The source
    /// record is read into its own shapes (authenticated by its content manifest), then every
    /// learned tensor is copied by name: embedding rows by (registry, name) into the grown table,
    /// encoder input rows by lane and flag name, relation types by relation name (forward and
    /// reverse). New embedding rows, new encoder columns (v7 lanes, new flags) and new relation
    /// types are zero; the descriptor blocks start closed. Outputs on any v7 input equal the
    /// source's outputs on the same state.
    pub fn load_descriptor_migration(path:&std::path::Path,manifest:&serde_json::Value,hidden:usize,
        joint:bool,device:&Device)->Result<Self,Box<dyn std::error::Error>> {
        let schema=&manifest["schema"];
        if schema["numeric_lanes"].as_u64()!=Some(NUMERIC_LANES as u64) {return Err("source numeric lanes differ".into());}
        let registries=manifest["registries"].as_array().ok_or("missing source registries")?;
        let old_flags:Vec<&str>=schema["flags"].as_array().ok_or("missing source flags")?.iter()
            .map(|f|f.as_str().ok_or("invalid source flag")).collect::<Result<_,_>>()?;
        let old_relations:Vec<&str>=schema["relations"].as_array().ok_or("missing source relations")?.iter()
            .map(|f|f.as_str().ok_or("invalid source relation")).collect::<Result<_,_>>()?;
        let width=crate::native_batch::embedding_width();
        let old_width=registries.iter().filter_map(|r|r["embedding_width"].as_u64()).max().ok_or("missing source width")? as usize;
        if old_width!=width {return Err("source embedding width differs".into());}
        let names=registries.iter().map(registry_names).collect::<Result<Vec<_>,_>>()?;
        let old_rows=1+names.iter().map(Vec::len).sum::<usize>();
        let mut source=if joint {Self::init_joint_v2(hidden,device)}else{Self::init_v2(hidden,device)};
        source.embedding=EmbeddingConfig::new(old_rows,width).init(device);
        source.encoder=LinearConfig::new(width+NUMERIC_LANES*4+old_flags.len()*2,hidden).init(device);
        source.v2.as_mut().unwrap().children.types=EmbeddingConfig::new(2*old_relations.len()+1,hidden).init(device);
        source.descriptors=None;
        let source=source.try_load_record(burn::store::ModuleRecord::load(path)?)?;

        let rows=crate::native_batch::table_rows();
        let old_table=source.embedding.weight.val().into_data().try_to_vec::<f32>()?;
        let mut table=vec![0.;rows*width];
        table[..width].copy_from_slice(&old_table[..width]);
        let mut old_offset=0;
        for (registry,names) in registries.iter().zip(&names) {
            let mut offset=0;
            for current in REGISTRIES {
                if registry["name"]==current.name {
                    for (index,name) in names.iter().enumerate() {
                        if let Some(new)=manifest::resolve_0113_vocabulary_index(current.name,name,current.names)? {
                            table[(offset+new+1)*width..][..width].copy_from_slice(&old_table[(old_offset+index+1)*width..][..width]);
                        }
                    }
                }
                offset+=current.count;
            }
            old_offset+=names.len();
        }
        let old_encoder=source.encoder.weight.val().into_data().try_to_vec::<f32>()?;
        let mut encoder=vec![0.;(width+NUMBERS)*hidden];
        encoder[..(width+NUMERIC_LANES*4)*hidden].copy_from_slice(&old_encoder[..(width+NUMERIC_LANES*4)*hidden]);
        for (old,flag) in old_flags.iter().enumerate() {
            let new=Flag::ALL.iter().position(|f|format!("{f:?}")==*flag).ok_or_else(||format!("flag {flag} was removed"))?;
            for channel in 0..2 {
                encoder[(width+NUMERIC_LANES*4+2*new+channel)*hidden..][..hidden]
                    .copy_from_slice(&old_encoder[(width+NUMERIC_LANES*4+2*old+channel)*hidden..][..hidden]);
            }
        }
        let relation_names=Namespace::Relation.registry().unwrap().names;
        let old_types=source.v2.as_ref().unwrap().children.types.weight.val().into_data().try_to_vec::<f32>()?;
        let types=remap_relation_types(&old_types,&old_relations,relation_names,hidden,
            vec![0.;(2*Relation::COUNT+1)*hidden])?;
        let tensor=|values:Vec<f32>,shape:[usize;2]|Tensor::<2>::from_data(TensorData::new(values,shape),device)
            .set_require_grad(device.is_autodiff());
        let mut model=source;
        model.embedding.weight=model.embedding.weight.map(|_|tensor(table,[rows,width]));
        model.encoder.weight=model.encoder.weight.map(|_|tensor(encoder,[width+NUMBERS,hidden]));
        let children=&mut model.v2.as_mut().unwrap().children;
        children.types.weight=children.types.weight.clone().map(|_|tensor(types,[2*Relation::COUNT+1,hidden]));
        model.close_descriptors(device);
        Ok(model)
    }
    pub fn into_relational_warm_start(mut self,device:&Device)->Result<Self,String> {
        if self.is_v2() {return Err("policy is already relational; refusing to discard learned residuals".into());}
        let width=crate::native_batch::embedding_width();
        let source=self.embedding.weight.val().into_data().try_to_vec::<f32>().map_err(|e|e.to_string())?;
        let mut target=vec![0.;crate::native_batch::table_rows()*width];
        target[..width].copy_from_slice(&source[..width]);
        for (row,&old) in manifest::v1_lookup().iter().enumerate().skip(1) {
            if old!=0 {target[row*width..][..width].copy_from_slice(&source[old as usize*width..][..width]);}
        }
        self.embedding.weight=self.embedding.weight.map(|_|Tensor::from_data(
            TensorData::new(target,[crate::native_batch::table_rows(),width]),device).set_require_grad(device.is_autodiff()));
        // The relational encoder appends the v7-lane channels; they start at zero.
        let hidden=self.hidden;
        self.encoder.weight=self.encoder.weight.map(|weight|Tensor::cat(vec![weight,
            Tensor::<2>::zeros([NUMBERS-crate::native_batch::V1_NUMBERS,hidden],device)],0));
        let mut next=super::v2::RelationalPolicy::init(self.hidden,device);
        next.actor=LinearConfig::new(self.hidden,1).with_initializer(burn::nn::Initializer::Zeros).init(device);
        next.critic=LinearConfig::new(self.hidden,1).with_initializer(burn::nn::Initializer::Zeros).init(device);
        self.v2=Some(next);
        self.close_descriptors(device);
        Ok(self)
    }
    /// Preserve the actor; the new owner block starts inert and the team critic is refit separately.
    pub fn into_joint_warm_start(self, device:&Device)->Self {
        let joint=self.is_joint();
        let mut next=Self::init_joint(self.hidden,device);
        next.embedding=self.embedding;
        next.encoder=self.encoder;
        next.actor=self.actor;
        if joint {
            next.actor_hidden=self.actor_hidden;
        }else{
            let hidden=self.hidden;
            next.actor_hidden.weight=self.actor_hidden.weight.map(|weight|
                Tensor::cat(vec![weight,Tensor::<2>::zeros([hidden,hidden],device)],0));
            next.actor_hidden.bias=self.actor_hidden.bias;
        }
        next.critic=self.critic;
        next.v2=self.v2;
        next.descriptors=self.descriptors;
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn warm_start_preserves_the_old_actor_and_adds_no_owner_preference() {
        let _rng_guard=crate::RNG_TEST_LOCK.lock().unwrap();
        let device=Device::flex();
        let old=NativePolicy::init(8,&device);
        let embedding=old.embedding.weight.val().into_data();
        let input=crate::native::tests::public_observation(0.25);
        let mut before=CpuWorkspace::default();
        CpuPolicy::copy_from(&old).forward(&input,&mut before);
        let next=old.into_joint_warm_start(&device);
        assert!(next.is_joint());
        assert_eq!(embedding,next.embedding.weight.val().into_data());
        let hidden=next.hidden;
        let actor_hidden=next.actor_hidden.weight.val().into_data().try_to_vec::<f32>().unwrap();
        assert!(actor_hidden[actor_hidden.len()-hidden*hidden..].iter().all(|&value|value==0.));
        let mut after=CpuWorkspace::default();
        CpuPolicy::copy_from(&next).forward(&input,&mut after);
        for(a,b)in before.logp.iter().zip(&after.logp){assert_eq!(a.to_bits(),b.to_bits());}

        let joint=NativePolicy::init_joint(8,&device);
        let joint_actor=joint.actor_hidden.weight.val().into_data();
        let joint_critic=joint.critic.weight.val().into_data();
        let migrated=joint.into_joint_warm_start(&device);
        assert_eq!(joint_actor,migrated.actor_hidden.weight.val().into_data());
        assert_eq!(joint_critic,migrated.critic.weight.val().into_data());
    }
    #[test]
    fn relational_transfer_preserves_raw_logits_values_and_learned_baseline() {
        let _guard=crate::RNG_TEST_LOCK.lock().unwrap();
        let device=Device::flex().autodiff();
        let obs=super::super::v2_tests::observation();
        let input=NativeDecision::from_view(obs.view().unwrap()).unwrap();
        let packed=crate::native_batch::NativeHostBatch::pack(&[&input]).upload(&device);
        for joint in [false,true] {
            let old=if joint {NativePolicy::init_joint(8,&device)}else{NativePolicy::init(8,&device)};
            let before=old.logits_packed(&packed);
            let next=old.into_relational_warm_start(&device).unwrap();
            assert!(next.is_v2());
            let after=next.logits_packed(&packed);
            assert_eq!(before.0.into_data(),after.0.clone().into_data());
            assert_eq!(before.1.into_data(),after.1.into_data());
            let grads=after.0.sum().backward();
            let grad=next.v2.as_ref().unwrap().actor.weight.grad(&grads).unwrap().into_data().try_to_vec::<f32>().unwrap();
            assert!(grad.iter().any(|x|x.abs()>1e-7));
            assert!(next.into_relational_warm_start(&device).is_err());
        }
    }

    #[test]
    fn vocabulary_0113_migration_remaps_renames_drops_flags_v7_lanes_and_all_four_relation_blocks() {
        let _guard=crate::RNG_TEST_LOCK.lock().unwrap();
        let device=Device::flex();
        let manifest=manifest::pre_0113_v7_manifest();
        let h=8usize;
        let width=crate::native_batch::embedding_width();
        for joint in [false,true] {
            let (mut source,names,old_flags,old_relations)=init_source_v7_shapes(manifest,h,joint,&device).unwrap();
            let old_rows=1+names.iter().map(Vec::len).sum::<usize>();
            // Give every source embedding row a unique signature so dropped rows cannot hide.
            let old_table:Vec<f32>=(0..old_rows*width).map(|i| {
                let row=i/width;
                if row==0 {0.}
                else if i%width==0 {row as f32*1e-4}
                else {((row*997+i%width*31+1)%10007) as f32/5003.-1.0}
            }).collect();
            let old_inputs=width+NUMERIC_LANES*4+old_flags.len()*2+NUMERIC_LANES*4;
            let old_enc:Vec<f32>=(0..old_inputs*h).map(|i|((i*19+3)%199) as f32/103.-0.95).collect();
            let old_rel_rows=2*old_relations.len()+1;
            let mk_types=|salt:usize|->Vec<f32> {
                (0..old_rel_rows*h).map(|i|((i*23+salt)%173) as f32/89.-0.9).collect()
            };
            let mk_gates=|salt:usize|->Vec<f32> {
                (0..old_rel_rows).map(|i|((i*11+salt)%29) as f32/31.+0.15).collect()
            };
            let t2=|v:Vec<f32>,s:[usize;2]|Tensor::<2>::from_data(TensorData::new(v,s),&device);
            let t1=|v:Vec<f32>|{let n=v.len();Tensor::<1>::from_data(TensorData::new(v,[n]),&device)};
            source.embedding.weight=source.embedding.weight.map(|_|t2(old_table.clone(),[old_rows,width]));
            source.encoder.weight=source.encoder.weight.map(|_|t2(old_enc,[old_inputs,h]));
            source.v2.as_mut().unwrap().children.types.weight=source.v2.as_ref().unwrap().children.types.weight.clone()
                .map(|_|t2(mk_types(5),[old_rel_rows,h]));
            {
                let d=source.descriptors.as_mut().unwrap();
                d.links.types.weight=d.links.types.weight.clone().map(|_|t2(mk_types(17),[old_rel_rows,h]));
                d.links.gates=burn::module::Param::from_tensor(t1(mk_gates(3)));
                d.children2.types.weight=d.children2.types.weight.clone().map(|_|t2(mk_types(29),[old_rel_rows,h]));
                d.links2.types.weight=d.links2.types.weight.clone().map(|_|t2(mk_types(43),[old_rel_rows,h]));
                d.links2.gates=burn::module::Param::from_tensor(t1(mk_gates(7)));
                d.round2=burn::module::Param::from_tensor(t1(vec![0.65]));
                d.fanout=burn::module::Param::from_tensor(t1(vec![0.42]));
                d.slot_gate=burn::module::Param::from_tensor(t1(vec![0.58]));
            }
            let dir=std::env::temp_dir().join(format!("vocab-0113-test-{joint}-{}-{}",std::process::id(),
                std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
            std::fs::create_dir_all(&dir).unwrap();
            let bpk=dir.join("policy.bpk");
            source.save_file(&bpk).unwrap();

            let migrated=NativePolicy::load_vocabulary_migration(&bpk,manifest,h,joint,&device).unwrap();
            let scorer=SourceV7Scorer::load(&bpk,manifest,h,joint).unwrap();
            let new_table=migrated.embedding.weight.val().into_data().try_to_vec::<f32>().unwrap();

            // Retained names and rename successors keep their learned embedding rows.
            let mut cur_offsets=std::collections::HashMap::new();
            let mut off=0;
            for r in REGISTRIES {cur_offsets.insert(r.name,off);off+=r.count;}
            let mut old_off=0;
            for (reg,reg_names) in manifest["registries"].as_array().unwrap().iter().zip(&names) {
                let rname=reg["name"].as_str().unwrap();
                let cur_reg=REGISTRIES.iter().find(|r|r.name==rname).unwrap();
                for (idx,nm) in reg_names.iter().enumerate() {
                    let src_slice=&old_table[(old_off+idx+1)*width..][..width];
                    match manifest::resolve_0113_vocabulary_index(rname,nm,cur_reg.names).unwrap() {
                        Some(cur_idx)=>{
                            let dst_slice=&new_table[(cur_offsets[rname]+cur_idx+1)*width..][..width];
                            assert_eq!(dst_slice,src_slice,"mismatch on {rname}::{nm}");
                        }
                        None=>{
                            assert!(!new_table.chunks_exact(width).skip(1).any(|r|r==src_slice),
                                "dropped row {rname}::{nm} leaked into migrated table");
                        }
                    }
                }
                old_off+=reg_names.len();
            }
            let arrow_status=REGISTRIES.iter().find(|r|r.name=="ArrowStatus").unwrap();
            for i in 0..arrow_status.count {
                let s=&new_table[(cur_offsets["ArrowStatus"]+i+1)*width..][..width];
                assert!(s.iter().all(|v|v.is_finite()) && s.iter().any(|&v|v!=0.),
                    "new ArrowStatus[{i}] must use the fresh embedding initializer");
            }
            let impales=Relation::Impales.index();
            for links in [&migrated.descriptors.as_ref().unwrap().links,&migrated.descriptors.as_ref().unwrap().links2] {
                let g=links.gates.val().into_data().try_to_vec::<f32>().unwrap();
                assert_eq!(g[impales+1],0.,"forward Impales gate must be zero");
                assert_eq!(g[impales+1+Relation::COUNT],0.,"reverse Impales gate must be zero");
            }

            // Build an observation exercising renamed tokens, v7 Seat lane 15 (NEW_LANES),
            // forward+reverse main edges, forward+reverse link edges, Concept hub and fan-out.
            let mut obs=super::super::v2_tests::observation();
            let hit_count=Namespace::VarKey.registry().unwrap().names.iter().position(|&n|n=="HitCount").unwrap();
            let proceed=Namespace::EventOptionId.registry().unwrap().names.iter()
                .position(|&n|n=="FakeMerchantNFakeMerchantOnProceedButtonReleased").unwrap();
            let mut seat_row=Row {kind:RowKind::Seat,..Row::default()};
            seat_row.numbers.set_integer(15,3).unwrap();
            seat_row.flags.set(Flag::Alive,true);
            seat_row.flags.set(Flag::RetainKeyword,false);
            let extra_seat=obs.push_row(seat_row).unwrap();
            let mut opt=Row {kind:RowKind::EventOption,parent:RowHandle(1),
                detail:[ContentId::from_index(Namespace::EventOptionId,proceed).unwrap(),
                    ContentId::ABSENT,ContentId::ABSENT,ContentId::ABSENT,ContentId::ABSENT,
                    ContentId::from_index(Namespace::VarKey,hit_count).unwrap()],..Row::default()};
            opt.numbers.set_integer(0,2).unwrap();
            let opt_h=obs.push_row(opt).unwrap();
            let concept=obs.push_row(Row {kind:RowKind::Concept,parent:RowHandle(1),
                legacy_role:LegacyRowRole::V2Only,..Row::default()}).unwrap();
            obs.push_edge(Edge {from:RowHandle(7),to:RowHandle(6),relation:Relation::Applies}).unwrap();
            obs.push_edge(Edge {from:opt_h,to:extra_seat,relation:Relation::Modifies}).unwrap();
            obs.push_edge(Edge {from:RowHandle(7),to:concept,relation:Relation::Source}).unwrap();
            let cmd=Command::Solo(SoloCommand::EndTurn);
            obs.push_candidate(Candidate {action:ActionKind::EndTurn,source:RowHandle(2),
                target:RowHandle::ABSENT,present:true,legal:true,..Candidate::default()},
                Binding {decision:DecisionId::default(),command:cmd,..Binding::default()}).unwrap();
            obs.finish(DecisionStatus::Actionable).unwrap();
            let d=NativeDecision::from_view(obs.view().unwrap()).unwrap();

            let mut ws_src=CpuWorkspace::default();
            let (changed,src_val)=scorer.classify_and_score(&d,&mut ws_src).expect("unchanged 0.111-compatible state");
            assert!(!changed);
            let cpu_mig=CpuPolicy::copy_from(&migrated);
            let mut ws_mig=CpuWorkspace::default();
            let mig_val=cpu_mig.forward(&d,&mut ws_mig);
            assert_eq!(src_val.to_bits(),mig_val.to_bits(),"CPU source vs migrated value: {src_val} vs {mig_val}");
            for (a,b) in ws_src.logits.iter().zip(&ws_mig.logits) {
                assert_eq!(a.to_bits(),b.to_bits(),"CPU source vs migrated logit: {a} vs {b}");
            }
            for (a,b) in ws_src.logp.iter().zip(&ws_mig.logp) {
                assert_eq!(a.to_bits(),b.to_bits(),"CPU source vs migrated logp: {a} vs {b}");
            }
            let packed=crate::native_batch::NativeHostBatch::pack(&[&d]).upload(&device);
            let (flex_logits,flex_val)=migrated.logits_packed(&packed);
            let flex_logits=flex_logits.into_data().try_to_vec::<f32>().unwrap();
            let flex_val=flex_val.into_data().try_to_vec::<f32>().unwrap()[0];
            assert!((src_val-flex_val).abs()<2e-5,"Flex source vs migrated value: {src_val} vs {flex_val}");
            for (a,b) in ws_src.logits.iter().zip(flex_logits.iter().take(d.slots.len())) {
                assert!((a-b).abs()<2e-5,"Flex source vs migrated logit: {a} vs {b}");
            }
            let report=scorer.compare_packed(&bpk,&migrated,&[&d,&d],&device)
                .expect("same-backend packed source/migrated learner validation is mandatory");
            assert_eq!(report["pass"],true);
            let mut corrupt=migrated.clone();
            corrupt.critic.bias=corrupt.critic.bias.map(|bias|bias.map(|v|v+1.));
            assert!(scorer.compare_packed(&bpk,&corrupt,&[&d,&d],&device).is_err(),
                "a changed learner critic must fail same-backend acceptance");

            // Impales shares both endpoints with an active Applies link.
            let mut with_impales=d.clone();
            with_impales.links.push([7,6,Relation::Impales.wire_id() as usize]);
            with_impales.links.sort_unstable();
            let mut ws_imp=CpuWorkspace::default();
            let imp_val=cpu_mig.forward(&with_impales,&mut ws_imp);
            assert_eq!(mig_val.to_bits(),imp_val.to_bits());
            assert_eq!(ws_mig.logits,ws_imp.logits);
            let p_imp=crate::native_batch::NativeHostBatch::pack(&[&with_impales]).upload(&device);
            let (imp_flex_logits,imp_flex_val)=migrated.logits_packed(&p_imp);
            assert_eq!(flex_val.to_bits(),imp_flex_val.into_data().try_to_vec::<f32>().unwrap()[0].to_bits());
            assert_eq!(&flex_logits[..d.slots.len()],&imp_flex_logits.into_data().try_to_vec::<f32>().unwrap()[..d.slots.len()]);

            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn vocabulary_0114_migration_keeps_names_drops_retired_rows_and_starts_new_names_fresh() {
        let _guard=crate::RNG_TEST_LOCK.lock().unwrap();
        let device=Device::flex();
        let manifest=manifest::v7_01131_manifest();
        let table=manifest::vocab_migration_0114();
        let h=8usize;
        let width=crate::native_batch::embedding_width();
        for joint in [false,true] {
            let (mut source,names,old_flags,_)=init_source_v7_shapes(manifest,h,joint,&device).unwrap();
            let old_rows=1+names.iter().map(Vec::len).sum::<usize>();
            let old_table:Vec<f32>=(0..old_rows*width).map(|i| {
                let row=i/width;
                if row==0 {0.} else if i%width==0 {row as f32*1e-4}
                else {((row*997+i%width*31+1)%10007) as f32/5003.-1.0}
            }).collect();
            let old_inputs=width+NUMERIC_LANES*4+old_flags.len()*2+NUMERIC_LANES*4;
            let old_enc:Vec<f32>=(0..old_inputs*h).map(|i|((i*19+3)%199) as f32/103.-0.95+(i/h) as f32*1e-3).collect();
            let t2=|v:Vec<f32>,s:[usize;2]|Tensor::<2>::from_data(TensorData::new(v,s),&device);
            source.embedding.weight=source.embedding.weight.map(|_|t2(old_table.clone(),[old_rows,width]));
            source.encoder.weight=source.encoder.weight.map(|_|t2(old_enc.clone(),[old_inputs,h]));
            let dir=std::env::temp_dir().join(format!("vocab-0114-test-{joint}-{}-{}",std::process::id(),
                std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
            std::fs::create_dir_all(&dir).unwrap();
            let bpk=dir.join("policy.bpk");
            let (critic,actor)=(source.critic.weight.val().into_data(),source.actor.weight.val().into_data());
            source.save_file(&bpk).unwrap();
            let migrated=NativePolicy::load_vocabulary_migration(&bpk,manifest,h,joint,&device).unwrap();
            let new_table=migrated.embedding.weight.val().into_data().try_to_vec::<f32>().unwrap();
            let row=|registry:&str,name:&str|->&[f32] {
                let mut off=0;
                for r in REGISTRIES {
                    if r.name==registry {
                        let i=r.names.iter().position(|&n|n==name).unwrap();
                        return &new_table[(off+i+1)*width..][..width];
                    }
                    off+=r.count;
                }
                unreachable!()
            };
            // Every 0.113.1 name keeps its learned row under the same name; dropped rows vanish.
            let mut old_off=0;
            for (reg,reg_names) in manifest["registries"].as_array().unwrap().iter().zip(&names) {
                let rname=reg["name"].as_str().unwrap();
                let cur=REGISTRIES.iter().find(|r|r.name==rname).unwrap();
                for (idx,nm) in reg_names.iter().enumerate() {
                    let src=&old_table[(old_off+idx+1)*width..][..width];
                    match manifest::resolve_0114_vocabulary_index(rname,nm,cur.names).unwrap() {
                        Some(_)=>assert_eq!(row(rname,nm),src,"{rname}::{nm} lost its row"),
                        None=>assert!(!new_table.chunks_exact(width).any(|r|r==src),"dropped {rname}::{nm} leaked"),
                    }
                }
                old_off+=reg_names.len();
            }
            // Added names are fresh rows, not a copy of any learned row (Twin Shot is not Rapid Shot).
            for added in table["added"].as_array().unwrap() {
                let fresh=row(added["registry"].as_str().unwrap(),added["name"].as_str().unwrap());
                assert!(fresh.iter().all(|v|v.is_finite()) && fresh.iter().any(|&v|v!=0.));
                assert!(!old_table.chunks_exact(width).any(|r|r==fresh),"{added} reused a learned row");
            }
            assert_ne!(row("CardId","TwinShot"),row("CardId","RapidShot"));
            // Flag columns move by name; DestroyAfterImpaled's pair is gone; lane blocks are kept.
            let new_enc=migrated.encoder.weight.val().into_data().try_to_vec::<f32>().unwrap();
            assert_eq!(new_enc.len(),(width+NUMBERS)*h);
            let lead=(width+NUMERIC_LANES*4)*h;
            assert_eq!(new_enc[..lead],old_enc[..lead]);
            for (old,flag) in old_flags.iter().enumerate() {
                let old_cols=&old_enc[(width+NUMERIC_LANES*4+2*old)*h..][..2*h];
                match Flag::ALL.iter().position(|f|format!("{f:?}")==*flag) {
                    Some(new)=>assert_eq!(&new_enc[(width+NUMERIC_LANES*4+2*new)*h..][..2*h],old_cols),
                    None=>{
                        assert_eq!(flag,"DestroyAfterImpaled");
                        assert!(!new_enc.chunks_exact(h).any(|c|c==&old_cols[..h]||c==&old_cols[h..]));
                    }
                }
            }
            let tail=NUMERIC_LANES*4*h;
            assert_eq!(new_enc[new_enc.len()-tail..],old_enc[old_enc.len()-tail..]);
            // Everything outside the vocabulary is the source's.
            assert_eq!(migrated.critic.weight.val().into_data(),critic);
            assert_eq!(migrated.actor.weight.val().into_data(),actor);
            let d=NativeDecision::from_view(super::super::v2_tests::observation().view().unwrap()).unwrap();
            let mut ws=CpuWorkspace::default();
            assert!(CpuPolicy::copy_from(&migrated).forward(&d,&mut ws).is_finite());
            // The frozen 0.111 source still takes its own path, and an unknown manifest is refused.
            let mut wrong=manifest.clone();wrong["content_hash"]="00".repeat(32).into();
            assert!(NativePolicy::load_vocabulary_migration(&bpk,&wrong,h,joint,&device).is_err());
            std::fs::remove_dir_all(dir).unwrap();
        }
    }
}
