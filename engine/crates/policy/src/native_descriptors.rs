//! Policy v7 descriptor parameters (OBS_FINAL_DESIGN.md §2.2, §4.2, §5.1). Every block is
//! inert in a migrated policy: link gates, the second round, the target fan-out and the
//! preview-target id slot start at zero, new embedding rows start at zero.
use super::*;
use crate::native_batch::NativeBatch;
use burn::{module::Param,tensor::IndexingUpdateOp};
use std::sync::OnceLock;

/// Auxiliary critic targets (§5.1): enemy HP when the enemy turn starts, own HP at the next
/// player turn start (log1p-scaled).
pub const AUX_TARGETS:usize=2;

#[derive(Module,Debug)]
pub(super) struct DescriptorPolicy {
    /// Round-1 link block (Applies/Reads/Modifies/Selects + Concept edges).
    pub(super) links:relations::LinkAggregation,
    /// Round 2 over the main and the link edges, scaled by `round2`.
    pub(super) children2:relations::ChildAggregation,
    pub(super) links2:relations::LinkAggregation,
    pub(super) round2:Param<Tensor<1>>,
    /// Weight of the fan-out mean added to a target-less candidate's target entity.
    pub(super) fanout:Param<Tensor<1>>,
    /// Weight of the id in the last detail lane (an existing token in a new place).
    pub(super) slot_gate:Param<Tensor<1>>,
    /// Auxiliary heads on the critic hidden layer.
    pub(super) aux:Linear,
}
impl DescriptorPolicy {
    /// `open` is 1 for a fresh lineage and 0 for a migrated one.
    pub(super) fn init(h:usize,open:f32,device:&Device)->Self {
        let scalar=|v:f32|Param::from_tensor(Tensor::full([1],v,device));
        Self {links:relations::LinkAggregation::init(h,open,device),
            children2:relations::ChildAggregation::init(h,device),
            links2:relations::LinkAggregation::init(h,1.,device),
            round2:scalar(open),fanout:scalar(open),slot_gate:scalar(open),
            aux:LinearConfig::new(h,AUX_TARGETS).with_initializer(burn::nn::Initializer::Zeros).init(device)}
    }
    /// `streamed`: the streamed edges' round-2 messages into main rows and their facts' pool share.
    pub(super) fn second_round(&self,p:&NativeBatch,entities:Tensor<3>,streamed:Option<(Tensor<3>,Tensor<3>)>)
        ->(Tensor<3>,Option<Tensor<3>>) {
        // γ₂ scales the gates inside the fused round; the streamed shares, present only on
        // streamed states, are scaled afterwards through a flat view, so γ₂'s gradient there
        // is one contiguous reduction.
        let gate=self.round2.val();
        let mut out=relations::round(p,entities,&self.children2,&self.links2,Some(gate.clone()));
        let scaled=|x:Tensor<3>|{let dims=x.dims();(x.reshape([dims.iter().product::<usize>()])*gate.clone()).reshape(dims)};
        let pools=streamed.map(|(main,pools)|{out=out.clone()+scaled(main);scaled(pools)});
        (out,pools)
    }
    /// [b, k, h] subject and target entities of every candidate, the targets plus the
    /// `fanout`-scaled fan-out mean of target-less candidates: one gather of the subject, target
    /// and fan-out rows ([b, 2k+fo, h]), and a [b, k, fo] mix of the fan-out rows into their
    /// candidates' targets. Its backward is one scatter into the entity gradient.
    pub(super) fn pick(&self,p:&NativeBatch,entities:Tensor<3>)->(Tensor<3>,Tensor<3>) {
        let [b,_,h]=entities.dims();
        let (k,fo,device)=(p.k,p.fo,entities.device());
        let refs=(p.r+p.k)*crate::native_batch::INT_ROW;
        let ints=|start:usize,width:usize|p.ints.clone().slice([0..b,start..start+width]);
        let layout=p.layout();
        let rows=Tensor::cat(vec![ints(refs,2*k),ints(layout.fan_i+fo,fo)],1).reshape([b,2*k+fo,1]).repeat_dim(2,h);
        let picked=entities.gather(1,rows);
        // `fanout` scales the [b, fo] weights, so its gradient reduces those, not [b, k, h].
        let weights=p.floats.clone().slice([0..b,layout.fan_f..layout.fan_f+fo])*self.fanout.val().reshape([1,1]);
        let columns=Tensor::<1,Int>::arange(0..fo as i64,&device).reshape([1,fo]);
        let mix=Tensor::<2>::zeros([b,k*fo],&device).scatter(1,ints(layout.fan_i,fo)*fo as i64+columns,weights,
            IndexingUpdateOp::Add).reshape([b,k,fo]);
        let targets=picked.clone().slice([0..b,k..2*k,0..h])+mix.matmul(picked.clone().slice([0..b,2*k..2*k+fo,0..h]));
        (picked.slice([0..b,0..k,0..h]),targets)
    }
}

/// Sparse descriptor bag M (§2.2): (model table row, atom table row, 1/√n) for every model
/// token with n atoms, in the physical offset table of this build's registries.
pub(super) fn descriptor_bag()->&'static (Vec<i32>,Vec<i32>,Vec<f32>) {
    static BAG:OnceLock<(Vec<i32>,Vec<i32>,Vec<f32>)>=OnceLock::new();
    BAG.get_or_init(|| {
        let mut offsets=std::collections::HashMap::new();
        let mut offset=0;
        for registry in REGISTRIES {offsets.insert(registry.namespace,offset);offset+=registry.count;}
        let (mut models,mut atoms,mut weights)=(Vec::new(),Vec::new(),Vec::new());
        for registry in REGISTRIES {
            for value in 1..=registry.count {
                let model=ContentId {namespace:registry.namespace,value:value as u16};
                let list=sts2_native_obs::atoms(model);
                if list.is_empty() {continue;}
                let weight=1./(list.len() as f32).sqrt();
                for atom in list {
                    models.push((offsets[&registry.namespace]+value) as i32);
                    atoms.push((offsets[&atom.namespace]+atom.value as usize) as i32);
                    weights.push(weight);
                }
            }
        }
        (models,atoms,weights)
    })
}

/// E + M·E: the sparse bag kernel on CubeCL devices, the dense reference elsewhere.
pub(super) fn descriptor_table(table:Tensor<2>)->Tensor<2> {
    let device=table.device();
    #[cfg(feature="gpu")]
    if relations::cube(&device) {
        let (indices,values,bag)=descriptor_csr(&device);
        return relations::bag_sum(table,indices,values,bag);
    }
    let (atoms,matrix)=descriptor_matrix(&device);
    table.clone()+matrix.matmul(table.select(0,atoms))
}

/// M as a dense [table rows, atoms] matrix over the distinct atom rows, resident per device:
/// E + M·E is one gather of distinct rows and one matmul, with no colliding scatter in either
/// direction (shared atoms made the sparse select/scatter form contend on atomics).
fn descriptor_matrix(device:&Device)->(Tensor<1,Int>,Tensor<2>) {
    static CACHE:std::sync::Mutex<Vec<(Device,Tensor<1,Int>,Tensor<2>)>>=std::sync::Mutex::new(Vec::new());
    let mut cache=CACHE.lock().unwrap();
    if let Some((_,atoms,matrix))=cache.iter().find(|(d,_,_)|d==device) {return (atoms.clone(),matrix.clone());}
    let (models,atoms,weights)=descriptor_bag();
    let mut columns:Vec<i32>=atoms.clone();
    columns.sort_unstable();columns.dedup();
    let rows=crate::native_batch::table_rows();
    let mut dense=vec![0f32;rows*columns.len()];
    for ((&model,atom),&weight) in models.iter().zip(atoms).zip(weights) {
        dense[model as usize*columns.len()+columns.binary_search(atom).unwrap()]+=weight;
    }
    let entry=(Tensor::<1,Int>::from_data(TensorData::new(columns.clone(),[columns.len()]),device),
        Tensor::<2>::from_data(TensorData::new(dense,[rows,columns.len()]),device));
    cache.push((device.clone(),entry.0.clone(),entry.1.clone()));
    entry
}

/// M in both CSR orientations, resident per device, for the CubeCL bag kernel: the forward
/// walks each model row's atoms, the backward each atom row's models (no atomics, and no
/// dense [rows, atoms] matmul over a matrix that is almost all zeros).
#[cfg(feature="gpu")]
fn descriptor_csr(device:&Device)->(Tensor<1,Int>,Tensor<1>,relations::Bag) {
    static CACHE:std::sync::Mutex<Vec<(Device,Tensor<1,Int>,Tensor<1>)>>=std::sync::Mutex::new(Vec::new());
    let (models,atoms,weights)=descriptor_bag();
    let (rows,nnz)=(crate::native_batch::table_rows(),models.len());
    let bag=relations::Bag{pointer:[0,rows+1+nnz],column:[rows+1,2*(rows+1)+nnz],value:[0,nnz]};
    let mut cache=CACHE.lock().unwrap();
    if let Some((_,indices,values))=cache.iter().find(|(d,_,_)|d==device) {return (indices.clone(),values.clone(),bag);}
    let (mut indices,mut values)=(Vec::with_capacity(2*(rows+1+nnz)),Vec::with_capacity(2*nnz));
    for (keys,others) in [(models,atoms),(atoms,models)] {
        // Stable counting sort by key: entries keep the bag's order within a row.
        let mut pointer=vec![0i32;rows+1];
        for &key in keys {pointer[key as usize+1]+=1;}
        for row in 0..rows {pointer[row+1]+=pointer[row];}
        let mut next=pointer.clone();
        let (mut column,mut value)=(vec![0i32;nnz],vec![0f32;nnz]);
        for ((&key,&other),&weight) in keys.iter().zip(others).zip(weights) {
            let at=&mut next[key as usize];
            column[*at as usize]=other;value[*at as usize]=weight;*at+=1;
        }
        indices.extend(pointer);indices.extend(column);values.extend(value);
    }
    let entry=(Tensor::<1,Int>::from_data(TensorData::new(indices.clone(),[indices.len()]),device),
        Tensor::<1>::from_data(TensorData::new(values.clone(),[values.len()]),device));
    cache.push((device.clone(),entry.0.clone(),entry.1.clone()));
    (entry.0,entry.1,bag)
}

pub(super) fn cpu_descriptor_table(base:&[f32],rows:usize,width:usize,models:&[i32],atoms:&[i32],weights:&[f32])->Vec<f32> {
    let mut entries=vec![std::collections::BTreeMap::<usize,f32>::new();rows];
    for ((&model,&atom),&weight) in models.iter().zip(atoms).zip(weights) {
        *entries[model as usize].entry(atom as usize).or_default()+=weight;
    }
    let mut table=vec![0.;rows*width];
    for (model,terms) in entries.iter().enumerate() {
        let target=&mut table[model*width..][..width];
        for (&atom,&weight) in terms {
            let source=&base[atom*width..][..width];
            for (sum,&value) in target.iter_mut().zip(source) {*sum+=weight*value;}
        }
    }
    for (value,&embedding) in table.iter_mut().zip(base) {*value+=embedding;}
    table
}

impl NativePolicy {
    /// Embedding table the gather reads: E, or E + M·E for a descriptor policy.
    pub(super) fn table(&self)->Tensor<2> {
        let table=self.embedding.weight.val();
        if self.descriptors.is_none() {return table;}
        descriptor_table(table)
    }
    /// Deterministic CPU expansion of E + M·E. Burn's Flex matmul can round the
    /// descriptor rows differently on x86 and wasm, so inference must not copy
    /// its target-specific materialized table.
    pub(super) fn cpu_table(&self)->Vec<f32> {
        let embedding=self.embedding.weight.val();
        let [rows,width]=embedding.dims();
        let base=embedding.into_data().try_to_vec::<f32>().unwrap();
        if self.descriptors.is_none() {return base;}
        let (models,atoms,weights)=descriptor_bag();
        cpu_descriptor_table(&base,rows,width,&models,&atoms,&weights)
    }
    /// Closes every descriptor block (migrations: outputs equal the source policy's).
    pub(super) fn close_descriptors(&mut self,device:&Device) {
        if self.v2.is_some() {self.descriptors=Some(DescriptorPolicy::init(self.hidden,0.,device));}
    }
}

#[cfg(test)]
mod cpu_tests {
    use super::cpu_descriptor_table;

    #[test]
    fn cpu_descriptor_terms_accumulate_before_embedding_base() {
        let base=[0.,1.,1.0e8,-1.0e8,0.25,2.];
        let models=[1,1,4,4,4,4];
        let atoms=[2,3,2,3,5,5];
        let weights=[1.,1.,0.5,0.5,0.125,0.125];

        let table=cpu_descriptor_table(&base,6,1,&models,&atoms,&weights);

        assert_eq!(table[1],1.);
        assert_eq!(table[4],0.75);
    }
}

#[cfg(all(test,feature="gpu"))]
mod tests {
    use super::*;
    #[test]
    #[ignore="requires an explicitly authorized CUDA run"]
    fn sparse_bag_kernel_matches_the_dense_reference_and_its_gradient() {
        let _guard=crate::RNG_TEST_LOCK.lock().unwrap();
        let (rows,width)=(crate::native_batch::table_rows(),crate::native_batch::embedding_width());
        let values=(0..rows*width).map(|i|((i%97) as f32-48.)/31.).collect::<Vec<_>>();
        let upstream=(0..rows*width).map(|i|((i%13) as f32-6.)/7.).collect::<Vec<_>>();
        let run=|device:Device| {
            let table=Tensor::<2>::from_data(TensorData::new(values.clone(),[rows,width]),&device).require_grad();
            let out=descriptor_table(table.clone());
            let grads=(out.clone()*Tensor::<2>::from_data(TensorData::new(upstream.clone(),[rows,width]),&device)).sum().backward();
            (out.into_data().try_to_vec::<f32>().unwrap(),table.grad(&grads).unwrap().into_data().try_to_vec::<f32>().unwrap())
        };
        let (cube,flex)=(run(Device::cuda(0).autodiff()),run(Device::flex().autodiff()));
        eprintln!("descriptor bag rows={rows} width={width} entries={}",descriptor_bag().0.len());
        for (name,a,b) in [("values",&cube.0,&flex.0),("grad",&cube.1,&flex.1)] {
            let error=a.iter().zip(b).map(|(a,b)|(a-b).abs()).fold(0.,f32::max);
            eprintln!("descriptor bag {name} max_abs={error:e}");
            assert!(error<1e-4,"{name}: {error}");
        }
    }
    #[test]
    #[ignore="requires an explicitly authorized CUDA run"]
    fn slot_sum_kernel_matches_gathered_rows_and_their_gradient() {
        let _guard=crate::RNG_TEST_LOCK.lock().unwrap();
        let (table_rows,width,slots,lanes,rows)=(97,64,crate::native_batch::SLOTS,crate::native_batch::SLOTS-1,301);
        let values=(0..table_rows*width).map(|i|((i%89) as f32-44.)/23.).collect::<Vec<_>>();
        // Absent ids (0), repeated ids within a row, and ids shared across rows.
        let ids=(0..rows*slots).map(|i|if i%3==0 {0} else {((i*7)%table_rows) as i64}).collect::<Vec<_>>();
        let upstream=(0..rows*width).map(|i|((i%13) as f32-6.)/7.).collect::<Vec<_>>();
        let device=Device::cuda(0).autodiff();
        let run=|kernel:bool| {
            let table=Tensor::<2>::from_data(TensorData::new(values.clone(),[table_rows,width]),&device).require_grad();
            let ids=Tensor::<2,Int>::from_data(TensorData::new(ids.clone(),[rows,slots]),&device);
            let out=if kernel {relations::slot_sum(table.clone(),ids,lanes)} else {
                let flat=ids.reshape([rows*slots,1]);
                let lane=Tensor::<1,Int>::arange(0..slots as i64,&device).repeat_dim(0,rows).reshape([rows*slots,1]);
                let present=flat.clone().not_equal_elem(0).float()*lane.lower_elem(lanes as i64).float();
                (table.clone().gather(0,flat.repeat_dim(1,width))*present).reshape([rows,slots,width]).sum_dim(1).squeeze_dim::<2>(1)
            };
            let grads=(out.clone()*Tensor::<2>::from_data(TensorData::new(upstream.clone(),[rows,width]),&device)).sum().backward();
            (out.into_data().try_to_vec::<f32>().unwrap(),table.grad(&grads).unwrap().into_data().try_to_vec::<f32>().unwrap())
        };
        let (kernel,gathered)=(run(true),run(false));
        for (name,a,b) in [("values",&kernel.0,&gathered.0),("grad",&kernel.1,&gathered.1)] {
            let error=a.iter().zip(b).map(|(a,b)|(a-b).abs()).fold(0.,f32::max);
            eprintln!("slot sum {name} max_abs={error:e}");
            assert!(error<1e-4,"{name}: {error}");
        }
    }
}
