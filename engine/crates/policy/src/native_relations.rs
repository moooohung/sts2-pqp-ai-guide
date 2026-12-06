use super::*;
use crate::native_batch::NativeBatch;
use burn::{module::Param,tensor::IndexingUpdateOp};

#[cfg(feature="gpu")]
#[path="native_relation_kernel.rs"]
mod kernel;
#[cfg(feature="gpu")]
pub(super) use kernel::{Bag,bag_sum,slot_sum};
/// Whether `device` runs the CubeCL kernels of this module.
pub(super) fn cube(device:&Device)->bool {
    #[cfg(feature="gpu")]
    if matches!(device.clone().inner().as_dispatch(),burn::backend::DispatchDevice::Cube(_)) {return true;}
    let _=device;
    false
}

/// One packed edge list: endpoints/types from `edge_i` (3·e ints), per-edge mass at float
/// `edge_f`, CSR from `csr_i`.
#[derive(Clone,Copy)]
pub(super) struct Edges {pub(super) edge_i:usize,pub(super) edge_f:usize,pub(super) csr_i:usize,pub(super) e:usize}
impl Edges {
    pub(super) fn main(p:&NativeBatch)->Self {
        let l=p.layout();
        Self{edge_i:l.edge_i,edge_f:l.edge_f,csr_i:l.csr_i,e:p.e}
    }
    pub(super) fn links(p:&NativeBatch)->Self {
        let l=p.layout();
        Self{edge_i:l.link_i,edge_f:l.link_f,csr_i:l.link_csr_i,e:p.le}
    }
}

/// Typed messages over one or two edge lists in one pass, each scaled by its packed mass and
/// by `gates[relation]` (list 1 reads type and gate rows offset by `RELATION_TYPES`);
/// `residual` adds `state`. `state` includes a zero absent-handle row at index zero.
pub(super) fn aggregate(p:&NativeBatch,state:Tensor<3>,types:Tensor<2>,gates:Tensor<1>,lists:&[Edges],residual:bool)->Tensor<3> {
    #[cfg(feature="gpu")]
    if cube(&state.device()) {return kernel::aggregate(p,state,types,gates,lists,residual);}
    aggregate_reference(p,state,types,gates,lists,residual)
}
fn aggregate_reference(p:&NativeBatch,state:Tensor<3>,types:Tensor<2>,gates:Tensor<1>,lists:&[Edges],residual:bool)->Tensor<3> {
    let h=state.dims()[2];
    let mut out=Tensor::<3>::zeros(state.dims(),&state.device());
    for (list,edges) in lists.iter().enumerate() {
        let (e,edge_i,offset)=(edges.e,edges.edge_i,list*crate::native_batch::RELATION_TYPES);
        if e==0 {continue;}
        let index=|side|p.ints.clone().slice([0..p.b,edge_i+side*e..edge_i+(side+1)*e])
            .reshape([p.b,e,1]).repeat_dim(2,h);
        let kinds=p.ints.clone().slice([0..p.b,edge_i+2*e..edge_i+3*e]).reshape([p.b*e])+offset as i64;
        let typed=types.clone().select(0,kinds.clone()).reshape([p.b,e,h]);
        let messages=gelu(state.clone().gather(1,index(0))*(typed+1.)+state.clone().gather(1,index(1)));
        let weights=p.floats.clone().slice([0..p.b,edges.edge_f..edges.edge_f+e])
            *gates.clone().select(0,kinds).reshape([p.b,e]);
        out=out.scatter(1,index(1),messages*weights.reshape([p.b,e,1]),IndexingUpdateOp::Add);
    }
    if residual {out=out+state;}
    out
}

/// A sparse typed message, nonlinear in both endpoints. Reverse messages have
/// distinct types, so directed map links cannot become undirected edges.
#[derive(Module, Debug)]
pub(super) struct ChildAggregation {
    pub(super) types: Embedding,
}
impl ChildAggregation {
    pub(super) fn init(hidden:usize,device:&Device)->Self {
        Self {types:EmbeddingConfig::new(2*Relation::COUNT+1,hidden).init(device)}
    }
    fn ones(&self)->Tensor<1> {
        let weight=self.types.weight.val();
        Tensor::ones([weight.dims()[0]],&weight.device())
    }
    /// `state` includes a zero absent-handle row at index zero.
    pub(super) fn forward(&self,p:&NativeBatch,state:Tensor<3>)->Tensor<3> {
        aggregate(p,state,self.types.weight.val(),self.ones(),&[Edges::main(p)],false)
    }
    #[cfg(all(test,feature="gpu"))]
    fn forward_reference(&self,p:&NativeBatch,state:Tensor<3>)->Tensor<3> {
        aggregate_reference(p,state,self.types.weight.val(),self.ones(),&[Edges::main(p)],false)
    }
}

/// A fused v7 message round (OBS_FINAL_DESIGN §4.2): `state` plus the typed messages over the
/// main edges (`children`) and the gated link edges (`links`) in one kernel. `scale` (γ₂ of the
/// second round) multiplies every gate, so it scales the round's messages but not the residual.
pub(super) fn round(p:&NativeBatch,state:Tensor<3>,children:&ChildAggregation,links:&LinkAggregation,
    scale:Option<Tensor<1>>)->Tensor<3> {
    let normalized=links.normalized_batch(p);
    let p=normalized.as_ref().unwrap_or(p);
    let types=Tensor::cat(vec![children.types.weight.val(),links.types.weight.val()],0);
    let (main,gates)=(children.ones(),links.gates.val());
    let gates=match scale {
        None=>Tensor::cat(vec![main,gates],0),
        Some(scale)=>Tensor::cat(vec![scale.clone().repeat_dim(0,main.dims()[0]),gates*scale],0),
    };
    aggregate(p,state,types,gates,&[Edges::main(p),Edges::links(p)],true)
}

/// Descriptor-link block (OBS_FINAL_DESIGN §4.2.3): typed messages over the link edge list,
/// normalised by link degrees only, each scaled by a learned gate of its directed relation.
/// A migrated policy starts with every gate at zero, so its outputs equal the source's.
#[derive(Module, Debug)]
pub(super) struct LinkAggregation {
    pub(super) types: Embedding,
    pub(super) gates: Param<Tensor<1>>,
}
impl LinkAggregation {
    fn normalized_batch(&self,p:&NativeBatch)->Option<NativeBatch> {
        if !p.has_impales {return None;}
        let l=p.layout();
        let kinds=p.ints.clone().slice([0..p.b,l.link_i+2*p.le..l.link_i+3*p.le]);
        let target=p.ints.clone().slice([0..p.b,l.link_i+p.le..l.link_i+2*p.le]);
        let weights=p.floats.clone().slice([0..p.b,l.link_f..l.link_f+p.le]);
        let fresh=kinds.clone().equal_elem(Relation::Impales.wire_id() as i32).float()
            +kinds.clone().equal_elem((Relation::Impales.wire_id() as usize+Relation::COUNT) as i32).float();
        // Existing relations retain the trained degree law. Impales contributes
        // |gate| to its directed endpoint's degree, so a closed gate is inert.
        // Detaching only the normalizer keeps the direct gate gradient at zero.
        let gates=self.gates.val().detach().abs().select(0,kinds.reshape([p.b*p.le])).reshape([p.b,p.le]);
        let factor=Tensor::<2>::ones([p.b,p.le],&weights.device())-fresh.clone()+fresh*gates;
        let degree=Tensor::<2>::zeros([p.b,p.r+1],&weights.device())
            .scatter(1,target.clone(),weights.clone()*factor,IndexingUpdateOp::Add);
        let denominator=degree.gather(1,target);
        let denominator=(denominator-weights.clone()).clamp_min(0.)+weights.clone();
        let denominator=denominator.clone().mask_fill(denominator.equal_elem(0.),1.);
        let mut normalized=p.clone();
        normalized.floats=Tensor::cat(vec![
            p.floats.clone().slice([0..p.b,0..l.link_f]),weights/denominator,
            p.floats.clone().slice([0..p.b,l.link_f+p.le..p.floats.dims()[1]])],1);
        Some(normalized)
    }
    pub(super) fn init(hidden:usize,gate:f32,device:&Device)->Self {
        Self::init_sized(Relation::COUNT,hidden,gate,device)
    }
    pub(super) fn init_sized(relations:usize,hidden:usize,gate:f32,device:&Device)->Self {
        Self {types:EmbeddingConfig::new(2*relations+1,hidden).init(device),
            gates:Param::from_tensor(Tensor::full([2*relations+1],gate,device))}
    }
    /// The link messages alone (no residual); the policy runs them fused in [`round`].
    pub(super) fn forward(&self,p:&NativeBatch,state:Tensor<3>)->Tensor<3> {
        let normalized=self.normalized_batch(p);
        let p=normalized.as_ref().unwrap_or(p);
        aggregate(p,state,self.types.weight.val(),self.gates.val(),&[Edges::links(p)],false)
    }
}

/// Key offset of link-block relations in the shared message cache.
const LINK_KEY:u32=1<<16;
pub(super) struct CpuChildAggregation {
    types:Vec<f32>,
    /// Link blocks: per-relation gates over `NativeDecision::links`.
    gates:Option<Vec<f32>>,
    hidden:usize,
}
/// Messages keyed by both endpoint encoding identities and the directed relation;
/// a message is a pure function of exactly these, so a hit is bit-identical.
#[derive(Default)]
pub(super) struct MessageCache {
    offsets:std::collections::HashMap<[u32;3],usize>,
    values:Vec<f32>,
}
impl MessageCache {
    pub(super) fn clear(&mut self) {self.offsets.clear();self.values.clear();}
    /// Releases capacity beyond `limit` entries of width `hidden`; call after `clear`.
    pub(super) fn shrink_to(&mut self,limit:usize,hidden:usize) {
        self.offsets.shrink_to(limit);self.values.shrink_to(limit.saturating_mul(hidden));
    }
    pub(super) fn len(&self)->usize {self.offsets.len()}
    pub(super) fn value_bytes(&self)->usize {self.values.len()*std::mem::size_of::<f32>()}
    /// Entries, value capacity (floats) and table capacity.
    #[cfg(test)]
    pub(super) fn footprint(&self)->[usize;3] {[self.offsets.len(),self.values.capacity(),self.offsets.capacity()]}
}
impl CpuChildAggregation {
    pub(super) fn copy_from(block:&ChildAggregation)->Self {
        Self {types:block.types.weight.val().into_data().try_to_vec().unwrap(),gates:None,
            hidden:block.types.weight.val().dims()[1]}
    }
    pub(super) fn copy_links(block:&LinkAggregation)->Self {
        Self {types:block.types.weight.val().into_data().try_to_vec().unwrap(),
            gates:Some(block.gates.val().into_data().try_to_vec().unwrap()),
            hidden:block.types.weight.val().dims()[1]}
    }
    /// A link block whose every gate is zero adds exactly nothing.
    pub(super) fn closed(&self)->bool {self.gates.as_ref().is_some_and(|g|g.iter().all(|&x|x==0.))}
    fn message(&self,state:&[f32],source:usize,target:usize,relation:usize,message:&mut [f32]) {
        let h=self.hidden;
        for (j,x) in message.iter_mut().enumerate() {
            *x=state[source*h+j]*(1.+self.types[relation*h+j])+state[target*h+j];
        }
        super::cpu::activate(message);
    }
    /// `cache` pairs a message cache with the encoding identity of each state row
    /// after the absent row (`keys[handle-1]`) and the most entries it may hold.
    pub(super) fn forward(&self,d:&NativeDecision,state:&[f32],out:&mut Vec<f32>,
        message:&mut Vec<f32>,degree:&mut Vec<u64>,mut cache:Option<(&mut MessageCache,&[u32],usize)>) {
        let h=self.hidden;
        out.resize(state.len(),0.);out.fill(0.);
        message.resize(h,0.);
        let relations=if self.gates.is_some() {d.fill_link_degree(degree);&d.links}
            else {d.fill_degree(degree);&d.relations};
        let key_offset=if self.gates.is_some() {LINK_KEY}else{0};
        let rel_count=(self.types.len()/h-1)/2;
        let weighted_degree=self.gates.as_ref().filter(|_|relations.iter().any(|e|
            e[2]==Relation::Impales.wire_id() as usize)).map(|gates| {
                let mut out=vec![0f64;d.rows.len()+1];
                for &[from,to,kind] in relations {
                    let mass=d.edge_mass(from,to) as f64;
                    if kind==Relation::Impales.wire_id() as usize {
                        out[to]+=mass*f64::from(gates[kind].abs());
                        out[from]+=mass*f64::from(gates[kind+rel_count].abs());
                    }else{out[to]+=mass;out[from]+=mass;}
                }
                out
            });
        for &[from,to,kind] in relations {
            for (source,target,relation) in [(from,to,kind),(to,from,kind+rel_count)] {
                let gate=self.gates.as_ref().map_or(1.,|g|g[relation]);
                if gate==0. {continue;}
                let values:&[f32]=if let Some((cache,keys,limit))=cache.as_mut() {
                    let id=|handle:usize|handle.checked_sub(1).map_or(0,|row|keys[row]);
                    let key=[id(source),id(target),relation as u32+key_offset];
                    if let Some(&offset)=cache.offsets.get(&key) {&cache.values[offset..][..h]}
                    else {
                        self.message(state,source,target,relation,message);
                        if key[0]!=super::cpu::UNCACHED && key[1]!=super::cpu::UNCACHED && cache.offsets.len()<*limit {
                            cache.offsets.insert(key,cache.values.len());
                            super::cpu::push_bounded(&mut cache.values,message,limit.saturating_mul(h));
                        }
                        &message[..]
                    }
                }else{
                    self.message(state,source,target,relation,message);
                    &message[..]
                };
                let mass=d.edge_mass(from,to);
                let weight=weighted_degree.as_ref().map_or_else(
                    ||super::weights::normalized(mass,degree[target]),
                    |degree|(mass as f64/degree[target].max(mass as f64)) as f32);
                let weight=if self.gates.is_some() {weight*gate}else{weight};
                for (x,&y) in out[target*h..][..h].iter_mut().zip(values) {*x+=y*weight;}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reviewer_closed_impales_preserves_shared_endpoint_and_gate_gradient() {
        let _guard=crate::RNG_TEST_LOCK.lock().unwrap();
        let device=Device::flex().autodiff();
        let mut before=super::super::tests::public_observation(0.25);
        before.rows.push(before.rows[1].clone());
        before.links=vec![[2,1,Relation::Applies.wire_id() as usize]];
        let mut after=before.clone();
        after.links.push([3,1,Relation::Impales.wire_id() as usize]);
        let mut block=LinkAggregation::init(1,1.,&device);
        let mut gates=vec![1.;2*Relation::COUNT+1];
        gates[Relation::Impales.wire_id() as usize]=0.;
        gates[Relation::Impales.wire_id() as usize+Relation::COUNT]=0.;
        block.gates=Param::from_tensor(Tensor::from_data(TensorData::new(gates,[2*Relation::COUNT+1]),&device).require_grad());
        let state=Tensor::<3>::from_data(TensorData::new(vec![0.,0.1,0.4,0.8],[1,4,1]),&device);
        let a=crate::native_batch::NativeHostBatch::pack(&[&before]).upload(&device);
        let b=crate::native_batch::NativeHostBatch::pack(&[&after]).upload(&device);
        let expected=block.forward(&a,state.clone());
        let actual=block.forward(&b,state.clone());
        assert_eq!(expected.into_data(),actual.clone().into_data(),
            "closed Impales must not halve an active Applies message at their shared endpoint");
        let grads=actual.sum().backward();
        let grad=block.gates.val().grad(&grads).unwrap().into_data().try_to_vec::<f32>().unwrap();
        assert!(grad[Relation::Impales.wire_id() as usize].abs()>1e-6,
            "the closed Impales gate must retain a learning path");
        let cpu=CpuChildAggregation::copy_links(&block);
        let mut outputs=[Vec::new(),Vec::new()];
        for (index,input) in [&before,&after].into_iter().enumerate() {
            cpu.forward(input,&[0.,0.1,0.4,0.8],&mut outputs[index],&mut Vec::new(),&mut Vec::new(),None);
        }
        assert_eq!(outputs[0],outputs[1],"production CPU messages must also remain unchanged");
    }
    #[test]
    fn typed_messages_aggregate_into_their_owner_and_preserve_reverse_direction() {
        let _guard=crate::RNG_TEST_LOCK.lock().unwrap();
        analytic_messages(Device::flex().autodiff());
    }
    #[cfg(feature="gpu")]
    #[test]
    #[ignore="requires an explicitly authorized CUDA run"]
    fn fused_relations_match_analytic_gradients_and_ragged_reference() {
        let _guard=crate::RNG_TEST_LOCK.lock().unwrap();
        analytic_messages(Device::cuda(0).autodiff());
        for h in [8,128,256] {
            let device=Device::cuda(0).autodiff();
            let mut a=super::super::tests::public_observation(0.);
            a.rows.extend([a.rows[1].clone(),a.rows[1].clone(),a.rows[1].clone()]);
            a.relations=vec![[2,1,1],[3,1,2],[4,1,3],[5,2,4],[2,3,5],[4,5,6],[5,3,7]];
            a.links=vec![[2,4,1],[5,1,3],[3,5,4],[4,4,2]];
            let mut b=a.clone();b.relations=vec![[3,2,3]];b.links=vec![[2,3,4]];
            let mut c=a.clone();c.relations.clear();c.links.clear();
            let host=crate::native_batch::NativeHostBatch::pack(&[&a,&b,&c]);
            let batch=host.upload(&device);
            let order=Tensor::<1,Int>::from_data(TensorData::new(vec![2,0,1],[3]),&device);
            let batch=batch.select(order);
            for p in [batch.clone(),batch.slice(1,3)] {
                let block=ChildAggregation::init(h,&device);
                let count=p.b*(p.r+1)*h;
                let values=(0..count).map(|i|if i/ h%(p.r+1)==0 {0.}else{((i%113) as f32-56.)/19.}).collect::<Vec<_>>();
                let input=Tensor::from_data(TensorData::new(values,[p.b,p.r+1,h]),&device).require_grad();
                let upstream=Tensor::from_data(TensorData::new((0..count).map(|i|((i%17) as f32-8.)/9.).collect::<Vec<_>>(),
                    [p.b,p.r+1,h]),&device);
                let fused=block.forward(&p,input.clone());
                // Cube's generic GELU backward uses a tanh approximation despite
                // its erf forward. Flex is the analytic-erf derivative oracle.
                let cpu=Device::flex().autodiff();
                let mut reference_block=ChildAggregation::init(h,&cpu);
                reference_block.types.weight=reference_block.types.weight.map(|_|Tensor::from_data(
                    block.types.weight.val().into_data(),&cpu).require_grad());
                let mut cpu_batch=p.clone();
                cpu_batch.ints=cpu_batch.ints.to_device(&cpu);
                cpu_batch.floats=cpu_batch.floats.to_device(&cpu);
                cpu_batch.bits=cpu_batch.bits.to_device(&cpu);
                let cpu_input=Tensor::from_data(input.clone().into_data(),&cpu).require_grad();
                let reference=reference_block.forward_reference(&cpu_batch,cpu_input.clone());
                let compare=|name:&str,a:Vec<f32>,b:Vec<f32>| {
                    let error=a.iter().zip(&b).map(|(a,b)|(a-b).abs()).fold(0.,f32::max);
                    eprintln!("fused_relation {name} hidden={h} batch={} max_abs={error:e}",p.b);
                    assert!(error<2e-4,"{name}: {error}");
                };
                compare("values",fused.clone().into_data().try_to_vec().unwrap(),reference.clone().into_data().try_to_vec().unwrap());
                let actual=(fused*upstream.clone()).sum().backward();
                let expected=(reference*upstream.clone().to_device(&cpu)).sum().backward();
                compare("state_grad",input.grad(&actual).unwrap().into_data().try_to_vec().unwrap(),
                    cpu_input.grad(&expected).unwrap().into_data().try_to_vec().unwrap());
                compare("type_grad",block.types.weight.grad(&actual).unwrap().into_data().try_to_vec().unwrap(),
                    reference_block.types.weight.grad(&expected).unwrap().into_data().try_to_vec().unwrap());
                // Fused v7 round: main + gated link messages + residual in one kernel; the
                // second round's γ multiplies every gate. Gates and γ get their gradients from
                // the same parameter pass as the types.
                let gates=(0..2*Relation::COUNT+1).map(|i|(i%5) as f32/4.-0.3).collect::<Vec<_>>();
                let gated=|block:LinkAggregation,device:&Device| {
                    let mut block=block;
                    block.gates=block.gates.map(|_|Tensor::from_data(TensorData::new(gates.clone(),[gates.len()]),device).require_grad());
                    block
                };
                let links=gated(LinkAggregation::init(h,1.,&device),&device);
                let mut reference_links=gated(LinkAggregation::init(h,1.,&cpu),&cpu);
                reference_links.types.weight=reference_links.types.weight.map(|_|Tensor::from_data(
                    links.types.weight.val().into_data(),&cpu).require_grad());
                for scale in [None,Some(0.37f32)] {
                    let tensor=|s:f32,device:&Device|Tensor::<1>::from_data(TensorData::new(vec![s],[1]),device).require_grad();
                    let (gpu_scale,cpu_scale)=(scale.map(|s|tensor(s,&device)),scale.map(|s|tensor(s,&cpu)));
                    let input=Tensor::from_data(input.clone().into_data(),&device).require_grad();
                    let cpu_input=Tensor::from_data(input.clone().into_data(),&cpu).require_grad();
                    let fused=round(&p,input.clone(),&block,&links,gpu_scale.clone());
                    let reference=round(&cpu_batch,cpu_input.clone(),&reference_block,&reference_links,cpu_scale.clone());
                    compare("round_values",fused.clone().into_data().try_to_vec().unwrap(),reference.clone().into_data().try_to_vec().unwrap());
                    let actual=(fused*upstream.clone()).sum().backward();
                    let expected=(reference*upstream.clone().to_device(&cpu)).sum().backward();
                    compare("round_state_grad",input.grad(&actual).unwrap().into_data().try_to_vec().unwrap(),
                        cpu_input.grad(&expected).unwrap().into_data().try_to_vec().unwrap());
                    compare("round_type_grad",block.types.weight.grad(&actual).unwrap().into_data().try_to_vec().unwrap(),
                        reference_block.types.weight.grad(&expected).unwrap().into_data().try_to_vec().unwrap());
                    compare("round_link_type_grad",links.types.weight.grad(&actual).unwrap().into_data().try_to_vec().unwrap(),
                        reference_links.types.weight.grad(&expected).unwrap().into_data().try_to_vec().unwrap());
                    compare("round_gate_grad",links.gates.grad(&actual).unwrap().into_data().try_to_vec().unwrap(),
                        reference_links.gates.grad(&expected).unwrap().into_data().try_to_vec().unwrap());
                    if let (Some(gpu_scale),Some(cpu_scale))=(gpu_scale,cpu_scale) {
                        let actual=f64::from(gpu_scale.grad(&actual).unwrap().into_data().try_to_vec::<f32>().unwrap()[0]);
                        let expected=f64::from(cpu_scale.grad(&expected).unwrap().into_data().try_to_vec::<f32>().unwrap()[0]);
                        eprintln!("fused_relation scale_grad hidden={h} batch={} actual={actual} expected={expected}",p.b);
                        assert!((actual-expected).abs()<=1e-4*expected.abs().max(1.),"scale_grad {actual} vs {expected}");
                    }
                }
            }
        }
    }
    fn analytic_messages(device:Device) {
        let mut d=super::super::tests::public_observation(0.);
        d.rows.push(d.rows[1].clone());
        d.relations=vec![[2,1,Relation::Parent.wire_id() as usize],[3,1,Relation::Owner.wire_id() as usize]];
        let p=crate::native_batch::NativeHostBatch::pack(&[&d]).upload(&device);
        let mut block=ChildAggregation::init(1,&device);
        // Forward types 0.1, 0.2 and reverse types 0.8, 0.9 for Parent (1) and Owner (2).
        let types=(0..2*Relation::COUNT+1).map(|i|if i>Relation::COUNT {(i-Relation::COUNT+7) as f32/10.}
            else {i as f32/10.}).collect::<Vec<_>>();
        block.types.weight=block.types.weight.map(|_|Tensor::from_data(
            TensorData::new(types,[2*Relation::COUNT+1,1]),&device).require_grad());
        let mut state=vec![0.;p.r+1];state[1..4].copy_from_slice(&[1.,2.,3.]);
        let input=Tensor::from_data(TensorData::new(state.clone(),[1,p.r+1,1]),&device).require_grad();
        let result=block.forward(&p,input.clone());
        let values=result.clone().into_data().try_to_vec::<f32>().unwrap();
        let phi=|x:f32|0.5*x*(1.+libm::erff(x/std::f32::consts::SQRT_2));
        assert!((values[1]-(phi(3.2)+phi(4.6))*0.5).abs()<2e-6);
        assert!((values[2]-phi(3.8)).abs()<2e-6);
        assert!((values[3]-phi(4.9)).abs()<2e-6);
        assert_eq!(values[0],0.);
        let mut cpu=Vec::new();
        CpuChildAggregation::copy_from(&block).forward(&d,&state,&mut cpu,&mut Vec::new(),&mut Vec::new(),None);
        assert!(values.iter().zip(cpu).all(|(a,b)|(a-b).abs()<2e-6));
        let grads=result.sum().backward();
        let grad=block.types.weight.grad(&grads).unwrap().into_data().try_to_vec::<f32>().unwrap();
        let derivative=|x:f32|0.5*(1.+libm::erff(x/std::f32::consts::SQRT_2))
            +x*(-0.5*x*x).exp()/(2.*std::f32::consts::PI).sqrt();
        for (index,expected) in [(1,derivative(3.2)),(2,1.5*derivative(4.6)),
            (1+Relation::COUNT,derivative(3.8)),(2+Relation::COUNT,derivative(4.9))] {assert!((grad[index]-expected).abs()<3e-6);}
        assert_eq!(grad[0],0.);
        let input_grad=input.grad(&grads).unwrap().into_data().try_to_vec::<f32>().unwrap();
        for (i,expected) in [
            (1,0.5*derivative(3.2)+0.5*derivative(4.6)+1.8*derivative(3.8)+1.9*derivative(4.9)),
            (2,0.55*derivative(3.2)+derivative(3.8)),
            (3,0.6*derivative(4.6)+derivative(4.9)),
        ] {assert!((input_grad[i]-expected).abs()<4e-6);}
    }
    #[test]
    fn gated_link_messages_match_cpu_and_closed_gates_add_nothing() {
        let _guard=crate::RNG_TEST_LOCK.lock().unwrap();
        let device=Device::flex();
        let mut d=super::super::tests::public_observation(0.);
        d.rows.extend([d.rows[1].clone(),d.rows[1].clone()]);
        d.links=vec![[2,1,Relation::Applies.wire_id() as usize],[3,2,Relation::Reads.wire_id() as usize],
            [4,1,Relation::Applies.wire_id() as usize]];
        let p=crate::native_batch::NativeHostBatch::pack(&[&d]).upload(&device);
        let h=4;
        let state=(0..(p.r+1)*h).map(|i|if i<h {0.}else{((i%11) as f32-5.)/7.}).collect::<Vec<_>>();
        let input=||Tensor::<3>::from_data(TensorData::new(state.clone(),[1,p.r+1,h]),&device);
        for gate in [0.,0.7] {
            let block=LinkAggregation::init(h,gate,&device);
            let actual=block.forward(&p,input()).into_data().try_to_vec::<f32>().unwrap();
            let mut expected=Vec::new();
            CpuChildAggregation::copy_links(&block).forward(&d,&state,&mut expected,&mut Vec::new(),&mut Vec::new(),None);
            assert!(actual.iter().zip(&expected).all(|(a,b)|(a-b).abs()<3e-6),"gate {gate}");
            assert_eq!(gate==0.,actual.iter().all(|&x|x==0.));
        }
    }
    #[test]
    fn ragged_relation_transport_survives_batch_permutation_and_slicing() {
        let _guard=crate::RNG_TEST_LOCK.lock().unwrap();
        let device=Device::flex();
        let mut a=super::super::tests::public_observation(0.);
        a.rows.push(a.rows[1].clone());
        a.relations=vec![[2,1,Relation::Parent.wire_id() as usize],[3,1,Relation::Owner.wire_id() as usize]];
        let mut b=a.clone();b.relations=vec![[3,2,Relation::Target.wire_id() as usize]];
        let block=ChildAggregation::init(1,&device);
        let cpu=CpuChildAggregation::copy_from(&block);
        let p=crate::native_batch::NativeHostBatch::pack(&[&a,&b]).upload(&device);
        let order=Tensor::<1,Int>::from_data(TensorData::new(vec![1,0],[2]),&device);
        let shuffled=p.select(order);
        for (lane,d) in [&b,&a].into_iter().enumerate() {
            let slice=shuffled.slice(lane,lane+1);
            let mut state=vec![0.;slice.r+1];state[1..4].copy_from_slice(&[1.,2.,3.]);
            let actual=block.forward(&slice,Tensor::from_data(TensorData::new(state.clone(),[1,slice.r+1,1]),&device))
                .into_data().try_to_vec::<f32>().unwrap();
            let mut expected=Vec::new();
            cpu.forward(d,&state,&mut expected,&mut Vec::new(),&mut Vec::new(),None);
            assert!(actual.iter().zip(expected).all(|(a,b)|(a-b).abs()<3e-6));
        }
    }
}
