use super::*;
use std::sync::OnceLock;

pub fn v1_content_manifest()->&'static serde_json::Value {
    static MANIFEST:OnceLock<serde_json::Value>=OnceLock::new();
    MANIFEST.get_or_init(|| {
        let frozen_schema:serde_json::Value=serde_json::from_str(include_str!("native_v1_schema.json")).unwrap();
        let manifest:serde_json::Value=serde_json::from_str(include_str!("native_v1_manifest.json")).unwrap();
        assert_eq!(manifest["schema"],frozen_schema["schema"],"frozen V1 manifest schema drifted");
        assert_eq!(manifest["schema_version"],frozen_schema["schema_version"],"frozen V1 manifest version drifted");
        assert_eq!(manifest["schema_hash"],frozen_schema["schema_hash"],"frozen V1 manifest schema hash drifted");
        let content=sts2_native_obs::content_hash::content_hash(&manifest);
        let hex=content.iter().map(|n|format!("{n:02x}")).collect::<String>();
        assert_eq!(hex,"1aa956aaa5d62afd852d040d0c67e2ff1eb6d1cfec6e1d736188f48e15fe0107",
            "compiled V1 vocabulary differs from main 8425a02c; explicit migration required");
        assert_eq!(manifest["content_hash"].as_str(),Some(hex.as_str()));
        manifest
    })
}

/// Frozen observation manifest of the pre-0.113 policy v7/v8 trainer (capture 0861bfa1,
/// schema 0849b53e..., content 8b812b34...).
pub fn pre_0113_v7_manifest()->&'static serde_json::Value {
    static MANIFEST:OnceLock<serde_json::Value>=OnceLock::new();
    MANIFEST.get_or_init(|| {
        let manifest:serde_json::Value=serde_json::from_str(include_str!("native_v7_0111_manifest.json")).unwrap();
        assert_eq!(manifest["schema_version"].as_u64(),Some(2));
        assert_eq!(manifest["schema_hash"].as_str(),
            Some("0849b53e204a5b4bffe4925396b70577185118f05ab7b1f248cb5c6dbc96ee2c"));
        let content=sts2_native_obs::content_hash::content_hash(&manifest);
        let hex=content.iter().map(|n|format!("{n:02x}")).collect::<String>();
        assert_eq!(hex,"8b812b34fc81ce8df90c1cf251c2882f7324e17f9412c5ea4526fb46cd1f9bac",
            "frozen pre-0.113 v7 vocabulary content hash mismatch");
        assert_eq!(manifest["content_hash"].as_str(),Some(hex.as_str()));
        manifest
    })
}

/// Full checkpoint manifest written by the pre-0.113 policy v7 (solo) / v8 (joint) trainer.
pub fn pre_0113_v7_checkpoint_manifest(joint:bool)->serde_json::Value {
    serde_json::json!({"policy_version":3,
        "architecture":"typed_sparse_residual_direct_seat_global_three_pools_nonlinear_value_descriptor_bag_gated_links_two_rounds_fanout_aux_v7",
        "action_support":"monotone_multiselect_original_faults_v2",
        "observation":observation_identity(pre_0113_v7_manifest(),joint)})
}

/// Shipped 0.111 -> 0.113 vocabulary rename and drop table (docs/sim_0113_port.md §D items 2-3).
pub fn vocab_migration_0113()->&'static serde_json::Value {
    static MIGRATION:OnceLock<serde_json::Value>=OnceLock::new();
    MIGRATION.get_or_init(||serde_json::from_str(include_str!("native_0113_vocab_migration.json")).unwrap())
}

/// Frozen observation manifest of the 0.113.1 policy v7/v8 trainer (main 0ddc1a39, capture
/// a6cc282c, schema 9a804c76..., content 0ea2c7ae...): the vocabulary before 0.114.0.
pub fn v7_01131_manifest()->&'static serde_json::Value {
    static MANIFEST:OnceLock<serde_json::Value>=OnceLock::new();
    MANIFEST.get_or_init(|| {
        let manifest:serde_json::Value=serde_json::from_str(include_str!("native_v7_01131_manifest.json")).unwrap();
        assert_eq!(manifest["schema_version"].as_u64(),Some(2));
        assert_eq!(manifest["schema_hash"].as_str(),
            Some("9a804c76f1460bdfdfa3a699575fe05fd132c28cd2ad071682fff6f7d9de47c1"));
        let content=sts2_native_obs::content_hash::content_hash(&manifest);
        let hex=content.iter().map(|n|format!("{n:02x}")).collect::<String>();
        assert_eq!(hex,"0ea2c7aeb48513a8ff2193b3f38d47c333dc962e24c064a1e80c12e1f4ee2b1f",
            "frozen 0.113.1 v7 vocabulary content hash mismatch");
        assert_eq!(manifest["content_hash"].as_str(),Some(hex.as_str()));
        manifest
    })
}

/// Full checkpoint manifest written by the 0.113.1 policy v7 (solo) / v8 (joint) trainer.
pub fn v7_01131_checkpoint_manifest(joint:bool)->serde_json::Value {
    serde_json::json!({"policy_version":3,
        "architecture":"typed_sparse_residual_direct_seat_global_three_pools_nonlinear_value_descriptor_bag_gated_links_two_rounds_fanout_aux_v7",
        "action_support":"monotone_multiselect_original_faults_v2",
        "observation":observation_identity(v7_01131_manifest(),joint)})
}

/// Frozen 0.114.0 manifest before the Dread power rows were appended.
pub fn v7_0114_manifest()->&'static serde_json::Value {
    static MANIFEST:OnceLock<serde_json::Value>=OnceLock::new();
    MANIFEST.get_or_init(|| {
        let manifest:serde_json::Value=serde_json::from_str(include_str!("native_v7_0114_manifest.json")).unwrap();
        assert_eq!(manifest["schema_version"].as_u64(),Some(2));
        assert_eq!(manifest["schema_hash"].as_str(),
            Some("560a199786a63ab5a23806e305fe209518774577b5c650d66249ac70d8a2bacb"));
        let content=sts2_native_obs::content_hash::content_hash(&manifest);
        let hex=content.iter().map(|n|format!("{n:02x}")).collect::<String>();
        assert_eq!(hex,"a2aecadbca397a91b47f005d83964a772bf7a5a3983f0181e7b864596fffd5a5",
            "frozen 0.114.0 v7 vocabulary content hash mismatch");
        assert_eq!(manifest["content_hash"].as_str(),Some(hex.as_str()));
        manifest
    })
}

pub fn v7_0114_checkpoint_manifest(joint:bool)->serde_json::Value {
    serde_json::json!({"policy_version":3,
        "architecture":"typed_sparse_residual_direct_seat_global_three_pools_nonlinear_value_descriptor_bag_gated_links_two_rounds_fanout_aux_v7",
        "action_support":"monotone_multiselect_original_faults_v2",
        "observation":observation_identity(v7_0114_manifest(),joint)})
}

/// 0.113.1 -> 0.114.0 vocabulary table (docs/sim_0114_port.md §D): no renames; dropped
/// entries and flags lose their rows; `added` names start from fresh embeddings.
pub fn vocab_migration_0114()->&'static serde_json::Value {
    static MIGRATION:OnceLock<serde_json::Value>=OnceLock::new();
    MIGRATION.get_or_init(||serde_json::from_str(include_str!("native_0114_vocab_migration.json")).unwrap())
}

fn listed(table:&serde_json::Value,key:&str,registry_name:&str,name:&str)->bool {
    table[key].as_array().is_some_and(|rows|rows.iter().any(|d|d["registry"]==registry_name && d["name"]==name))
}

/// Maps a 0.113.1 `(registry, name)` to its current index; `Ok(None)` only for an entry the
/// 0.114.0 table drops. Names are never re-pointed: Rapid Shot keeps its own row.
pub fn resolve_0114_vocabulary_index(registry_name:&str,source_name:&str,current_names:&[&str])->Result<Option<usize>,String> {
    let dropped=listed(vocab_migration_0114(),"dropped",registry_name,source_name);
    match current_names.iter().position(|&n|n==source_name) {
        Some(_) if dropped=>Err(format!("dropped vocabulary entry {registry_name}::{source_name} still exists")),
        Some(index)=>Ok(Some(index)),
        None if dropped=>Ok(None),
        None=>Err(format!("unmapped 0.113.1 vocabulary entry {registry_name}::{source_name}")),
    }
}

/// Exhaustively verifies the compiled vocabulary against the frozen 0.113.1 manifest: every
/// source name keeps its own row or is listed as dropped, every new name is listed as added,
/// flags differ only by the dropped ones, relations are unchanged.
pub fn validate_0114_vocabulary_contract()->Result<(),String> {
    let current:serde_json::Value=serde_json::from_str(CONTENT_MANIFEST_JSON).map_err(|e|e.to_string())?;
    let table=vocab_migration_0114();
    let source=v7_01131_manifest();
    if current["original_dll_capture"]!=table["to_capture"] {
        return Err("compiled capture differs from 0.114 migration target capture".into());
    }
    if source["original_dll_capture"]!=table["from_capture"] {
        return Err("frozen 0.113.1 capture differs from 0.114 migration source capture".into());
    }
    if table["renames"].as_array().is_none_or(|r|!r.is_empty()) {
        return Err("0.114 vocabulary migration renames nothing".into());
    }
    let source_registries=source["registries"].as_array().ok_or("missing source registries")?;
    for current_reg in REGISTRIES {
        let source_ids=source_registries.iter().find(|r|r["name"]==current_reg.name)
            .and_then(|r|r["ids"].as_array()).ok_or_else(||format!("registry {} missing from 0.113.1",current_reg.name))?;
        let mut seen=vec![false;current_reg.count];
        for id in source_ids {
            let name=id["name"].as_str().ok_or("invalid source id name")?;
            if let Some(target)=resolve_0114_vocabulary_index(current_reg.name,name,current_reg.names)? {
                seen[target]=true;
            }
        }
        for (index,name) in current_reg.names.iter().enumerate() {
            if seen[index]==listed(table,"added",current_reg.name,name) {
                return Err(format!("{}::{name} must be either a 0.113.1 name or listed as added",current_reg.name));
            }
        }
    }
    if source_registries.len()!=REGISTRIES.len() {return Err("0.113.1 registry set differs".into());}
    for key in ["dropped","added"] {
        for row in table[key].as_array().ok_or("missing 0.114 table")? {
            let (reg_name,name)=(row["registry"].as_str().unwrap(),row["name"].as_str().unwrap());
            let in_source=source_registries.iter().find(|r|r["name"]==reg_name)
                .and_then(|r|r["ids"].as_array()).is_some_and(|ids|ids.iter().any(|i|i["name"]==name));
            if in_source!=(key=="dropped") {return Err(format!("{key} entry {reg_name}::{name} is misclassified"));}
        }
    }
    let source_flags=source["schema"]["flags"].as_array().ok_or("missing source flags")?;
    let dropped_flags=table["dropped_flags"].as_array().ok_or("missing dropped flags")?;
    let kept:Vec<_>=source_flags.iter().filter(|f|!dropped_flags.contains(f)).collect();
    let current_flags:Vec<String>=Flag::ALL.iter().map(|f|format!("{f:?}")).collect();
    if kept.len()+dropped_flags.len()!=source_flags.len()
        || kept.iter().map(|f|f.as_str().unwrap_or("")).ne(current_flags.iter().map(String::as_str)) {
        return Err("flags differ from 0.113.1 beyond the dropped ones".into());
    }
    if source["schema"]["relations"]!=current["schema"]["relations"] {
        return Err("relations differ from 0.113.1".into());
    }
    if Namespace::ArrowStatus.registry().unwrap().names!=["Retrieved","Away"] {
        return Err("unexpected 0.114.0 ArrowStatus vocabulary".into());
    }
    Ok(())
}

/// Maps a pre-0.113 `(registry, name)` to its current index in `current_names`, applying the
/// shipped item-2 rename table when `source_name` was renamed and returning `Ok(None)` only for
/// explicitly dropped item-3 entries.
pub fn resolve_0113_vocabulary_index(registry_name:&str,source_name:&str,current_names:&[&str])->Result<Option<usize>,String> {
    let table=vocab_migration_0113();
    let renames=table["renames"].as_array().ok_or("missing 0.113 rename table")?;
    let dropped=table["dropped"].as_array().ok_or("missing 0.113 dropped table")?;
    let is_dropped=dropped.iter().any(|d|d["registry"]==registry_name && d["name"]==source_name);
    if let Some(index)=current_names.iter().position(|&n|n==source_name) {
        if is_dropped {return Err(format!("dropped vocabulary entry {registry_name}::{source_name} still exists"));}
        return Ok(Some(index));
    }
    if let Some(rename)=renames.iter().find(|r|r["registry"]==registry_name && r["from"]==source_name) {
        if is_dropped {return Err(format!("vocabulary entry {registry_name}::{source_name} is both renamed and dropped"));}
        let to=rename["to"].as_str().ok_or("invalid rename target")?;
        let index=current_names.iter().position(|&n|n==to)
            .ok_or_else(||format!("rename target {registry_name}::{to} missing from current vocabulary"))?;
        return Ok(Some(index));
    }
    // A 0.111 name 0.113 kept and 0.114.0 dropped (CardCmd.Downgrade) has no current row either.
    if is_dropped || listed(vocab_migration_0114(),"dropped",registry_name,source_name) {return Ok(None);}
    Err(format!("unmapped source vocabulary entry {registry_name}::{source_name}"))
}

/// Exhaustively verifies the compiled 0.113 vocabulary against the frozen V1 and pre-0.113 v7
/// manifests and the shipped rename/drop contract.
pub fn validate_0113_vocabulary_contract()->Result<(),String> {
    let current:serde_json::Value=serde_json::from_str(CONTENT_MANIFEST_JSON).map_err(|e|e.to_string())?;
    let content=sts2_native_obs::content_hash::content_hash(&current);
    let hex=content.iter().map(|n|format!("{n:02x}")).collect::<String>();
    if current["content_hash"].as_str()!=Some(hex.as_str()) {
        return Err("compiled 0.113 content_hash does not match CONTENT_MANIFEST_JSON".into());
    }
    let table=vocab_migration_0113();
    if v7_01131_manifest()["original_dll_capture"]!=table["to_capture"] {
        return Err("frozen 0.113.1 capture differs from 0.113 migration target capture".into());
    }
    let source=pre_0113_v7_manifest();
    if source["original_dll_capture"]!=table["from_capture"] {
        return Err("frozen v7 capture differs from 0.113 migration source capture".into());
    }
    let _=v1_content_manifest();
    let _=v1_lookup();
    let source_registries=source["registries"].as_array().ok_or("missing source registries")?;
    for reg in source_registries {
        let reg_name=reg["name"].as_str().ok_or("invalid source registry name")?;
        let current_reg=REGISTRIES.iter().find(|r|r.name==reg_name)
            .ok_or_else(||format!("source registry {reg_name} missing from compiled REGISTRIES"))?;
        let mut seen=vec![false;current_reg.count];
        for id in reg["ids"].as_array().ok_or("invalid source registry ids")? {
            let name=id["name"].as_str().ok_or("invalid source id name")?;
            if let Some(target)=resolve_0113_vocabulary_index(reg_name,name,current_reg.names)? {
                if seen[target] {
                    return Err(format!("collision in {reg_name} at {}",current_reg.names[target]));
                }
                seen[target]=true;
            }
        }
    }
    for d in table["dropped"].as_array().unwrap() {
        let (reg_name,name)=(d["registry"].as_str().unwrap(),d["name"].as_str().unwrap());
        let in_source=source_registries.iter().find(|r|r["name"]==reg_name)
            .and_then(|r|r["ids"].as_array()).is_some_and(|ids|ids.iter().any(|i|i["name"]==name));
        if !in_source {return Err(format!("dropped entry {reg_name}::{name} was absent from pre-0.113 v7"));}
        if REGISTRIES.iter().find(|r|r.name==reg_name).is_some_and(|r|r.names.contains(&name)) {
            return Err(format!("dropped entry {reg_name}::{name} is still present in 0.113"));
        }
    }
    for r in table["renames"].as_array().unwrap() {
        let (reg_name,from,to)=(r["registry"].as_str().unwrap(),r["from"].as_str().unwrap(),r["to"].as_str().unwrap());
        let src_ids=source_registries.iter().find(|reg|reg["name"]==reg_name)
            .and_then(|reg|reg["ids"].as_array()).ok_or_else(||format!("missing source registry {reg_name}"))?;
        if !src_ids.iter().any(|i|i["name"]==from) {
            return Err(format!("rename source {reg_name}::{from} absent from pre-0.113 v7"));
        }
        if src_ids.iter().any(|i|i["name"]==to) {
            return Err(format!("rename target {reg_name}::{to} already existed in pre-0.113 v7"));
        }
        let cur=REGISTRIES.iter().find(|reg|reg.name==reg_name)
            .ok_or_else(||format!("missing current registry {reg_name}"))?;
        let (has_from,has_to)=(cur.names.contains(&from),cur.names.contains(&to));
        if has_from==has_to {
            return Err(format!("rename {reg_name}::{from}->{to} requires exactly one active name (from={has_from}, to={has_to})"));
        }
    }
    if !Namespace::RowKind.registry().unwrap().names.contains(&"Arrow") {
        return Err("missing RowKind::Arrow".into());
    }
    if Relation::Impales.wire_id()<LINK_RELATIONS_FROM {
        return Err("Relation::Impales must belong to the gated link block".into());
    }
    Ok(())
}

pub fn observation_manifest_metadata(relational:bool,joint:bool)->serde_json::Value {
    let manifest=if relational {serde_json::from_str(CONTENT_MANIFEST_JSON).unwrap()}
        else {v1_content_manifest().clone()};
    observation_identity(&manifest,joint)
}

fn observation_identity(manifest:&serde_json::Value,joint:bool)->serde_json::Value {
    let decode=|key:&str| {
        let text=manifest[key].as_str().unwrap();
        (0..32).map(|i|u8::from_str_radix(&text[2*i..2*i+2],16).unwrap()).collect::<Vec<_>>()
    };
    let schema=decode("schema_hash");
    let solo=serde_json::json!({"version":manifest["schema_version"],"schema":schema,"content":decode("content_hash")});
    if !joint {return solo;}
    let schema:[u8;32]=schema.try_into().unwrap();
    serde_json::json!({"solo":solo,"team_version":2,
        "team_schema":sts2_native_obs::content_hash::team_schema_hash(schema).as_slice(),
        "architecture":"actor5h_owner_pool_team_value_v1"})
}

pub fn manifest_metadata()->serde_json::Value {observation_manifest_metadata(false,false)}
pub fn joint_manifest_metadata()->serde_json::Value {observation_manifest_metadata(false,true)}
pub fn relational_manifest_metadata(joint:bool)->serde_json::Value {
    serde_json::json!({"policy_version":3,
        "architecture":"typed_sparse_residual_direct_seat_global_three_pools_nonlinear_value_descriptor_bag_gated_links_two_rounds_fanout_aux_v7",
        "action_support":POLICY_ACTION_SUPPORT,"observation":observation_manifest_metadata(true,joint)})
}
/// Relational checkpoint schema of this build (descriptor policy, OBS_FINAL_DESIGN.md §4.4).
pub fn relational_schema(joint:bool)->&'static str {if joint {"sts2-native-policy-v8"}else{"sts2-native-policy-v7"}}
/// The compiled observation manifest of policy v5/v6 (before descriptors): the only source
/// manifest the v7 migration accepts.
pub fn pre_descriptor_manifest()->serde_json::Value {
    serde_json::from_str(include_str!("native_v5_manifest.json")).unwrap()
}
/// The full checkpoint manifest a policy v5 (solo) / v6 (joint) trainer wrote (main 872d866a):
/// policy version, architecture, action support and, for v6, the team schema/architecture.
/// Frozen literals: this build's constants describe v7/v8 and must not drift into the source check.
pub fn pre_descriptor_checkpoint_manifest(joint:bool)->serde_json::Value {
    serde_json::json!({"policy_version":2,"architecture":"typed_sparse_residual_direct_seat_global_three_pools_nonlinear_value_v2",
        "action_support":"monotone_multiselect_original_faults_v2",
        "observation":observation_identity(&pre_descriptor_manifest(),joint)})
}
pub fn legacy_observation_mode()->String {"v1_compatibility".into()}
pub fn authenticate_observation_mode(mode:Option<&str>,relational:bool)->Result<(),String> {
    match (mode,relational) {
        (None|Some("v1_compatibility"),false)|(Some("v2"),true)=>Ok(()),
        _=>Err("observation mode does not authenticate the policy heads".into()),
    }
}
pub fn checkpoint_heads(state:&serde_json::Value)->Result<(bool,bool),String> {
    let heads=match state["schema"].as_str() {
        Some("sts2-native-policy-v3")=>(false,false),Some("sts2-native-policy-v4")=>(true,false),
        Some("sts2-native-policy-v7")=>(false,true),Some("sts2-native-policy-v8")=>(true,true),
        // v5/v6 predate the descriptor observation; only native_policy_migrate --descriptors reads them.
        Some("sts2-native-policy-v5"|"sts2-native-policy-v6")=>
            return Err("pre-descriptor relational checkpoint: migrate with native_policy_migrate --descriptors".into()),
        _=>return Err("unknown native checkpoint schema".into()),
    };
    let mode=state.get("observation_mode").map(|v|v.as_str().ok_or("invalid observation mode"))
        .transpose()?;
    authenticate_observation_mode(mode,heads.1)?;
    Ok(heads)
}
#[derive(Debug)]
pub enum CheckpointAuthenticationError {
    InvalidMetadata(String),
    Incompatible { reason:String },
}
impl std::fmt::Display for CheckpointAuthenticationError {
    fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result {
        match self {
            Self::InvalidMetadata(reason)|Self::Incompatible{reason}=>f.write_str(reason),
        }
    }
}
impl std::error::Error for CheckpointAuthenticationError {}

pub fn authenticate_checkpoint(state:&serde_json::Value)
    ->Result<(bool,bool),CheckpointAuthenticationError> {
    use CheckpointAuthenticationError::{InvalidMetadata,Incompatible};
    let (joint,relational)=checkpoint_heads(state).map_err(InvalidMetadata)?;
    let expected=if relational {relational_manifest_metadata(joint)}
        else {observation_manifest_metadata(false,joint)};
    if state["manifest"]==expected {return Ok((joint,relational));}
    // Only a complete frozen identity proves an older supported vocabulary;
    // arbitrary differences could be corrupt or unrecognized metadata.
    if relational && state["manifest"]==pre_0113_v7_checkpoint_manifest(joint) {
        return Err(Incompatible{reason:"native checkpoint requires 0.113 vocabulary migration".into()});
    }
    if relational && state["manifest"]==v7_01131_checkpoint_manifest(joint) {
        return Err(Incompatible{reason:"native checkpoint requires 0.114 vocabulary migration".into()});
    }
    if relational && state["manifest"]==v7_0114_checkpoint_manifest(joint) {
        return Err(Incompatible{reason:"native checkpoint requires Dread vocabulary migration".into()});
    }
    Err(InvalidMetadata("unrecognized native checkpoint manifest".into()))
}

pub(super) fn v1_table_rows()->usize {
    1+v1_content_manifest()["registries"].as_array().unwrap().iter()
        .map(|r|r["count"].as_u64().unwrap() as usize).sum::<usize>()
}
pub(super) fn v1_lookup()->&'static [i32] {
    static LOOKUP:OnceLock<Vec<i32>>=OnceLock::new();
    LOOKUP.get_or_init(|| {
        let mut lookup=vec![0;crate::native_batch::table_rows()];
        let registries=v1_content_manifest()["registries"].as_array().unwrap();
        let mut old_offset=0;
        for registry in registries {
            let mut offset=0;
            for current in REGISTRIES {
                if registry["name"]==current.name {
                    for id in registry["ids"].as_array().unwrap() {
                        let name=id["name"].as_str().unwrap();
                        if let Some(index)=resolve_0113_vocabulary_index(current.name,name,current.names).unwrap() {
                            assert_eq!(lookup[offset+index+1],0,
                                "duplicate V1 lookup target for {}::{name}",current.name);
                            lookup[offset+index+1]=(old_offset+id["wire"].as_u64().unwrap() as usize) as i32;
                        }
                    }
                    break;
                }
                offset+=current.count;
            }
            old_offset+=registry["count"].as_u64().unwrap() as usize;
        }
        lookup
    })
}

pub(super) fn v1_ids()->&'static [ContentId] {
    static IDS:OnceLock<Vec<ContentId>>=OnceLock::new();
    IDS.get_or_init(|| {
        let mut ids=vec![ContentId::ABSENT;v1_table_rows()];
        let mut current=0;
        for registry in REGISTRIES {
            for value in 1..=registry.count {
                current+=1;
                let old=v1_lookup()[current];
                if old>0 {ids[old as usize]=ContentId::from_index(registry.namespace,value-1).unwrap();}
            }
        }
        ids
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frozen_v1_and_v7_manifests_authenticate_and_0113_vocabulary_contract_holds() {
        validate_0113_vocabulary_contract().unwrap();
        assert_eq!(v1_content_manifest()["content_hash"].as_str(),
            Some("1aa956aaa5d62afd852d040d0c67e2ff1eb6d1cfec6e1d736188f48e15fe0107"));
        assert_eq!(pre_0113_v7_manifest()["content_hash"].as_str(),
            Some("8b812b34fc81ce8df90c1cf251c2882f7324e17f9412c5ea4526fb46cd1f9bac"));
        assert_eq!(pre_0113_v7_manifest()["schema_hash"].as_str(),
            Some("0849b53e204a5b4bffe4925396b70577185118f05ab7b1f248cb5c6dbc96ee2c"));
        // Renamed V1 tokens round-trip cleanly between current ContentIds and V1 ordinals.
        let hit_count=Namespace::VarKey.registry().unwrap().names.iter().position(|&n|n=="HitCount").unwrap();
        let proceed=Namespace::EventOptionId.registry().unwrap().names.iter()
            .position(|&n|n=="FakeMerchantNFakeMerchantOnProceedButtonReleased").unwrap();
        let mut offsets=std::collections::HashMap::new();
        let mut off=0;
        for r in REGISTRIES {offsets.insert(r.namespace,off);off+=r.count;}
        for (ns,idx) in [(Namespace::VarKey,hit_count),(Namespace::EventOptionId,proceed)] {
            let v1_row=v1_lookup()[offsets[&ns]+idx+1];
            assert!(v1_row>0,"renamed V1 token {ns:?}[{idx}] must map to its frozen V1 row");
            assert_eq!(v1_ids()[v1_row as usize],ContentId::from_index(ns,idx).unwrap());
        }
        // Pending Ambergris -> ExtraTurn rule works both before and after engine rename.
        assert_eq!(resolve_0113_vocabulary_index("PowerId","Ambergris",&["Weak","Ambergris"]).unwrap(),Some(1));
        assert_eq!(resolve_0113_vocabulary_index("PowerId","Ambergris",&["Weak","ExtraTurn"]).unwrap(),Some(1));
        assert_eq!(resolve_0113_vocabulary_index("Hook","IsHealthBarVisible",&["OnPlay"]).unwrap(),None);
        assert!(resolve_0113_vocabulary_index("Hook","UnknownRemovedHook",&["OnPlay"]).is_err());
        // 0.111 CardCmd.Downgrade survived 0.113 but 0.114.0 dropped it.
        assert_eq!(resolve_0113_vocabulary_index("Command","CardCmd.Downgrade",&["CardCmd.Upgrade"]).unwrap(),None);
    }

    #[test]
    fn frozen_0114_manifest_requires_the_dread_vocabulary_migration() {
        let _=v7_0114_manifest();
        let state=serde_json::json!({"schema":"sts2-native-policy-v7","observation_mode":"v2",
            "manifest":v7_0114_checkpoint_manifest(false)});
        assert!(matches!(authenticate_checkpoint(&state),
            Err(CheckpointAuthenticationError::Incompatible{reason}) if reason.contains("Dread vocabulary migration")));
    }
    #[test]
    fn frozen_01131_manifest_authenticates_and_0114_vocabulary_contract_holds() {
        validate_0114_vocabulary_contract().unwrap();
        let cards=Namespace::CardId.registry().unwrap().names;
        // Rapid Shot keeps its 0.113.1 row; Twin Shot and Optimism are new names, never aliases.
        assert!(resolve_0114_vocabulary_index("CardId","RapidShot",cards).unwrap().is_some());
        for added in ["TwinShot","Optimism"] {
            assert!(cards.contains(&added));
            assert!(listed(vocab_migration_0114(),"added","CardId",added));
        }
        assert_eq!(resolve_0114_vocabulary_index("PowerId","FreeCard",Namespace::PowerId.registry().unwrap().names).unwrap(),None);
        assert_eq!(resolve_0114_vocabulary_index("ArrowStatus","Destroyed",&["Retrieved","Away"]).unwrap(),None);
        assert!(resolve_0114_vocabulary_index("PowerId","FreeCard",&["FreeCard"]).is_err());
        assert!(resolve_0114_vocabulary_index("CardId","NotACard",cards).is_err());
        // The 0.113.1 checkpoint identity is recognized and sent to the explicit migration.
        for joint in [false,true] {
            let state=serde_json::json!({"schema":relational_schema(joint),"observation_mode":"v2",
                "manifest":v7_01131_checkpoint_manifest(joint)});
            assert_eq!(authenticate_checkpoint(&state).unwrap_err().to_string(),
                "native checkpoint requires 0.114 vocabulary migration");
        }
    }
}
