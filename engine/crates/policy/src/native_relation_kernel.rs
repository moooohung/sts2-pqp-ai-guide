use burn::{
    backend::{Dispatch,TensorMetadata,backend_extension,tensor::{FloatTensor,IntTensor},
        autodiff::{Autodiff,NodeId,
            checkpoint::{base::Checkpointer,strategy::CheckpointStrategy},
            grads::Gradients,ops::{Backward,Ops,OpsKind}}},
    tensor::{Shape,Slice,Tensor as BurnTensor},
};
use burn_cubecl::{CubeBackend,tensor::CubeTensor,kernel::into_contiguous};
use cubecl::{cube,prelude::*};
use crate::native_batch::NativeBatch;

/// The packed edge lists of one fused round: list 0, and list 1 when `e[1]>0`. List 1's
/// relation `k` reads type and gate row `kinds+k`. `residual` adds the input state to the output.
#[derive(Clone,Copy,Debug)]
pub(super) struct Lists {edge_i:[usize;2],edge_f:[usize;2],csr_i:[usize;2],e:[usize;2],kinds:usize,residual:usize}

#[backend_extension(Autodiff,Cube,Fusion)]
trait RelationBackend:burn::backend::Backend {
    #[fusion(dtype=state,shape=state)]
    fn relation_sum(state:FloatTensor<Self>,types:FloatTensor<Self>,gates:FloatTensor<Self>,indices:IntTensor<Self>,
        weights:FloatTensor<Self>,lists:Lists)->FloatTensor<Self>;
    /// Flat: the state gradient ([b, rows, h]), then per batch lane the type partials
    /// ([b, types, 2h] channels 0..h) and the gate partials (channels h..2h, Σ over the lane's
    /// edges of that relation of mass·gelu(message)·grad[target]).
    #[fusion(dtype=state,shape=backward_shape(state,types))]
    fn relation_backward(state:FloatTensor<Self>,types:FloatTensor<Self>,gates:FloatTensor<Self>,indices:IntTensor<Self>,
        weights:FloatTensor<Self>,grad:FloatTensor<Self>,lists:Lists)->FloatTensor<Self>;
    /// `table + S·table` for the sparse S in `bag`'s first orientation.
    #[fusion(dtype=table,shape=table)]
    fn bag_sum(table:FloatTensor<Self>,indices:IntTensor<Self>,values:FloatTensor<Self>,bag:Bag)->FloatTensor<Self>;
    /// [rows, w]: per row of `ids` ([rows, slots]), the sum of `table` rows over its first
    /// `lanes` ids, skipping the absent id 0.
    #[fusion(dtype=table,shape=slot_shape(ids,table))]
    fn slot_sum(table:FloatTensor<Self>,ids:IntTensor<Self>,lanes:usize)->FloatTensor<Self>;
    /// The table gradient of [`slot_sum`] (shape of `table`, which it reads for the shape alone).
    #[fusion(dtype=grad,shape=table)]
    fn slot_backward(table:FloatTensor<Self>,ids:IntTensor<Self>,grad:FloatTensor<Self>,lanes:usize)->FloatTensor<Self>;
}
fn slot_shape(ids:&Shape,table:&Shape)->Shape {Shape::new([ids[0],table[1]])}

/// The id-embedding sum of the encoder, without a gathered [rows·slots, w] copy: absent ids
/// cost nothing in either direction (most detail lanes are absent), and the backward adds
/// only present ids into the table gradient.
pub(crate) fn slot_sum(table:BurnTensor<2>,ids:BurnTensor<2,burn::tensor::Int>,lanes:usize)->BurnTensor<2> {
    BurnTensor::from_dispatch(Dispatch::slot_sum(table.into_dispatch(),ids.into_dispatch(),lanes))
}
#[cube(launch)]
fn slot_kernel(table:&Tensor<f32>,ids:&Tensor<i32>,output:&mut Tensor<f32>,lanes:usize) {
    let position=ABSOLUTE_POS as usize;
    if position>=output.len() {terminate!();}
    let width=table.shape(1);
    let slots=ids.shape(1);
    let channel=position%width;
    let row=position/width;
    let mut sum=0.0_f32;
    for slot in 0..lanes {
        let id=ids[row*slots+slot] as usize;
        if id!=0 {sum+=table[id*width+channel];}
    }
    output[position]=sum;
}
#[cube(launch)]
fn slot_backward_kernel(ids:&Tensor<i32>,grad:&Tensor<f32>,output:&mut Tensor<Atomic<f32>>,lanes:usize) {
    let position=ABSOLUTE_POS as usize;
    if position>=grad.len() {terminate!();}
    let width=grad.shape(1);
    let slots=ids.shape(1);
    let channel=position%width;
    let row=position/width;
    let value=grad[position];
    for slot in 0..lanes {
        let id=ids[row*slots+slot] as usize;
        if id!=0 {output[id*width+channel].fetch_add(value);}
    }
}

/// A sparse [rows, rows] matrix S in two CSR orientations inside one int and one float
/// tensor: row pointers, column indices and values of S (index 0) and of Sᵀ (index 1).
/// `table + S·table` is linear, so its backward is `grad + Sᵀ·grad`: both directions are a
/// gather-reduce per output row, with no colliding scatter.
#[derive(Clone,Copy,Debug)]
pub(crate) struct Bag {pub(crate) pointer:[usize;2],pub(crate) column:[usize;2],pub(crate) value:[usize;2]}
impl Bag {
    fn transposed(self)->Self {
        let swap=|[a,b]:[usize;2]|[b,a];
        Self{pointer:swap(self.pointer),column:swap(self.column),value:swap(self.value)}
    }
}
pub(crate) fn bag_sum(table:BurnTensor<2>,indices:BurnTensor<1,burn::tensor::Int>,values:BurnTensor<1>,bag:Bag)->BurnTensor<2> {
    BurnTensor::from_dispatch(Dispatch::bag_sum(table.into_dispatch(),indices.into_dispatch(),values.into_dispatch(),bag))
}
#[cube(launch)]
fn bag_kernel(table:&Tensor<f32>,indices:&Tensor<i32>,values:&Tensor<f32>,output:&mut Tensor<f32>,
    pointer:usize,column:usize,value:usize) {
    let position=ABSOLUTE_POS as usize;
    if position>=output.len() {terminate!();}
    let width=table.shape(1);
    let channel=position%width;
    let row=position/width;
    let start=indices[pointer+row] as usize;
    let end=indices[pointer+row+1] as usize;
    let mut sum=table[position];
    for i in start..end {
        sum+=values[value+i]*table[(indices[column+i] as usize)*width+channel];
    }
    output[position]=sum;
}
fn backward_shape(state:&Shape,types:&Shape)->Shape {Shape::new([state.num_elements()+state[0]*types[0]*2*types[1]])}

/// One kernel over every list in `lists` (one or two); masses come from `p.floats`.
pub(super) fn aggregate(p:&NativeBatch,state:BurnTensor<3>,types:BurnTensor<2>,gates:BurnTensor<1>,
    lists:&[super::Edges],residual:bool)->BurnTensor<3> {
    let second=lists.get(1).copied().unwrap_or(super::Edges{edge_i:0,edge_f:0,csr_i:0,e:0});
    let lists=Lists{edge_i:[lists[0].edge_i,second.edge_i],edge_f:[lists[0].edge_f,second.edge_f],
        csr_i:[lists[0].csr_i,second.csr_i],e:[lists[0].e,second.e],kinds:crate::native_batch::RELATION_TYPES,
        residual:usize::from(residual)};
    BurnTensor::from_dispatch(Dispatch::relation_sum(state.into_dispatch(),types.into_dispatch(),gates.into_dispatch(),
        p.ints.clone().into_dispatch(),p.floats.clone().into_dispatch(),lists))
}

#[cube]
fn gelu(x:f32)->f32 {0.5_f32*x*(1.0_f32+<f32 as Erf>::erf(x*0.7071067811865476_f32))}
/// `offset`: the list's first row in `types` and `gates`.
#[cube]
fn message_input(state:&Tensor<f32>,types:&Tensor<f32>,indices:&Tensor<i32>,
    batch:usize,edge:usize,channel:usize,edge_i:usize,e:usize,offset:usize)->f32 {
    let h=state.shape(2);
    let base=batch*indices.stride(0)+edge_i;
    let from=indices[base+edge] as usize;
    let to=indices[base+e+edge] as usize;
    let kind=indices[base+2*e+edge] as usize+offset;
    state[batch*state.stride(0)+from*h+channel]*(1.0+types[kind*h+channel])
        +state[batch*state.stride(0)+to*h+channel]
}
#[cube]
fn list_sum(state:&Tensor<f32>,types:&Tensor<f32>,gates:&Tensor<f32>,indices:&Tensor<i32>,weights:&Tensor<f32>,
    batch:usize,row:usize,channel:usize,edge_i:usize,edge_f:usize,csr_i:usize,e:usize,offset:usize,kinds:usize)->f32 {
    let rows=state.shape(1);
    let base=batch*indices.stride(0);
    let list=csr_i+2*(rows+1)+kinds+1;
    let start=indices[base+csr_i+row] as usize;
    let end=indices[base+csr_i+row+1] as usize;
    let mut sum=0.0_f32;
    for i in start..end {
        let edge=indices[base+list+i] as usize;
        let x=message_input(state,types,indices,batch,edge,channel,edge_i,e,offset);
        let kind=indices[base+edge_i+2*e+edge] as usize+offset;
        sum+=gelu(x)*weights[batch*weights.stride(0)+edge_f+edge]*gates[kind];
    }
    sum
}

#[cube(launch)]
fn forward_kernel(state:&Tensor<f32>,types:&Tensor<f32>,gates:&Tensor<f32>,indices:&Tensor<i32>,
    weights:&Tensor<f32>,output:&mut Tensor<f32>,edge_i0:usize,edge_f0:usize,csr_i0:usize,e0:usize,
    edge_i1:usize,edge_f1:usize,csr_i1:usize,e1:usize,kinds:usize,residual:usize) {
    let position=ABSOLUTE_POS as usize;
    if position>=output.len() {terminate!();}
    let h=state.shape(2);
    let rows=state.shape(1);
    let channel=position%h;
    let row=(position/h)%rows;
    let batch=position/(h*rows);
    let mut sum=list_sum(state,types,gates,indices,weights,batch,row,channel,edge_i0,edge_f0,csr_i0,e0,0,kinds);
    if e1>0 {sum+=list_sum(state,types,gates,indices,weights,batch,row,channel,edge_i1,edge_f1,csr_i1,e1,kinds,kinds);}
    if residual==1 {sum+=state[position];}
    output[position]=sum;
}

/// One list's messages for one (lane, channel), walked once in target order: each message
/// adds its target and source state gradients and its type and gate partials. `partial` is the
/// lane's [types, 2h] partial block in `output`.
#[cube]
fn list_backward(state:&Tensor<f32>,types:&Tensor<f32>,gates:&Tensor<f32>,indices:&Tensor<i32>,
    weights:&Tensor<f32>,grad:&Tensor<f32>,output:&mut Tensor<f32>,batch:usize,channel:usize,partial:usize,
    edge_i:usize,edge_f:usize,csr_i:usize,e:usize,offset:usize,kinds:usize) {
    let h=state.shape(2);
    let rows=state.shape(1);
    let lane=batch*state.stride(0);
    let incoming=batch*grad.stride(0);
    let out=batch*rows*h;
    let base=batch*indices.stride(0);
    let list=csr_i+2*(rows+1)+kinds+1;
    let mass=batch*weights.stride(0)+edge_f;
    for row in 0..rows {
        let start=indices[base+csr_i+row] as usize;
        let end=indices[base+csr_i+row+1] as usize;
        if start<end {
            let target=state[lane+row*h+channel];
            let upstream=grad[incoming+row*h+channel];
            let mut sum=0.0_f32;
            for i in start..end {
                let edge=indices[base+list+i] as usize;
                let from=indices[base+edge_i+edge] as usize;
                let kind=indices[base+edge_i+2*e+edge] as usize+offset;
                let scale=1.0_f32+types[kind*h+channel];
                let source=state[lane+from*h+channel];
                let x=source*scale+target;
                let carried=weights[mass+edge]*upstream;
                // One erf serves the activation and its derivative.
                let cdf:f32=0.5_f32*(1.0_f32+<f32 as Erf>::erf(x*0.7071067811865476_f32));
                let message=(cdf+x*f32::exp(-0.5_f32*x*x)*0.3989422804014327_f32)*carried*gates[kind];
                sum+=message;
                let at=out+from*h+channel;
                output[at]=output[at]+message*scale;
                let at=partial+kind*2*h+channel;
                output[at]=output[at]+message*source;
                output[at+h]=output[at+h]+x*cdf*carried;
            }
            let at=out+row*h+channel;
            output[at]=output[at]+sum;
        }
    }
}

/// One thread per (lane, channel) owns that channel of every row and type of its lane, so every
/// message is evaluated once in the backward pass and every accumulation is a plain
/// read-modify-write in a fixed order (no atomics).
#[cube(launch)]
fn backward_kernel(state:&Tensor<f32>,types:&Tensor<f32>,gates:&Tensor<f32>,indices:&Tensor<i32>,
    weights:&Tensor<f32>,grad:&Tensor<f32>,output:&mut Tensor<f32>,edge_i0:usize,edge_f0:usize,csr_i0:usize,e0:usize,
    edge_i1:usize,edge_f1:usize,csr_i1:usize,e1:usize,kinds:usize,residual:usize) {
    let position=ABSOLUTE_POS as usize;
    let h=state.shape(2);
    let rows=state.shape(1);
    let batches=state.shape(0);
    if position>=batches*h {terminate!();}
    let channel=position%h;
    let batch=position/h;
    let count=types.shape(0);
    let out=batch*rows*h;
    let partial=batches*rows*h+batch*count*2*h;
    for row in 0..rows {
        let mut value=0.0_f32;
        if residual==1 {value=grad[batch*grad.stride(0)+row*h+channel];}
        output[out+row*h+channel]=value;
    }
    for slot in 0..2*count {output[partial+slot*h+channel]=0.0_f32;}
    list_backward(state,types,gates,indices,weights,grad,output,batch,channel,partial,edge_i0,edge_f0,csr_i0,e0,0,kinds);
    if e1>0 {list_backward(state,types,gates,indices,weights,grad,output,batch,channel,partial,edge_i1,edge_f1,csr_i1,e1,kinds,kinds);}
}

fn empty_like(state:&CubeTensor,shape:Shape)->CubeTensor {
    assert_eq!(state.dtype,burn::tensor::DType::F32,"native policy kernels require FP32");
    CubeTensor::new_contiguous(state.client.clone(),state.device.clone(),shape.clone(),
        state.client.empty(shape.num_elements()*4),state.dtype)
}
fn grid(tensor:&CubeTensor,elements:usize)->(CubeCount,CubeDim) {
    let dim=CubeDim::new_1d(256);
    (cubecl::calculate_cube_count_elemwise(&tensor.client,elements,dim),dim)
}
impl RelationBackend for CubeBackend {
    fn relation_sum(state:CubeTensor,types:CubeTensor,gates:CubeTensor,indices:CubeTensor,weights:CubeTensor,
        l:Lists)->CubeTensor {
        let state=into_contiguous(state);
        let types=into_contiguous(types);
        let gates=into_contiguous(gates);
        let output=empty_like(&state,state.shape());
        let (count,dim)=grid(&output,output.meta.num_elements());
        forward_kernel::launch(&output.client,count,dim,state.into_tensor_arg(),types.into_tensor_arg(),
            gates.into_tensor_arg(),indices.into_tensor_arg(),weights.into_tensor_arg(),output.clone().into_tensor_arg(),
            l.edge_i[0],l.edge_f[0],l.csr_i[0],l.e[0],l.edge_i[1],l.edge_f[1],l.csr_i[1],l.e[1],l.kinds,l.residual);
        output
    }
    fn relation_backward(state:CubeTensor,types:CubeTensor,gates:CubeTensor,indices:CubeTensor,weights:CubeTensor,
        grad:CubeTensor,l:Lists)->CubeTensor {
        let state=into_contiguous(state);
        let types=into_contiguous(types);
        let gates=into_contiguous(gates);
        let grad=into_contiguous(grad);
        let output=empty_like(&state,backward_shape(&state.shape(),&types.shape()));
        // b·h threads, one per (lane, channel): small blocks spread the lanes over every SM.
        let dim=CubeDim::new_1d(64);
        let count=cubecl::calculate_cube_count_elemwise(&output.client,state.shape()[0]*state.shape()[2],dim);
        backward_kernel::launch(&output.client,count,dim,state.into_tensor_arg(),types.into_tensor_arg(),
            gates.into_tensor_arg(),indices.into_tensor_arg(),weights.into_tensor_arg(),grad.into_tensor_arg(),
            output.clone().into_tensor_arg(),
            l.edge_i[0],l.edge_f[0],l.csr_i[0],l.e[0],l.edge_i[1],l.edge_f[1],l.csr_i[1],l.e[1],l.kinds,l.residual);
        output
    }
    fn bag_sum(table:CubeTensor,indices:CubeTensor,values:CubeTensor,bag:Bag)->CubeTensor {
        let table=into_contiguous(table);
        let output=empty_like(&table,table.shape());
        let (count,dim)=grid(&output,output.meta.num_elements());
        bag_kernel::launch(&output.client,count,dim,table.into_tensor_arg(),indices.into_tensor_arg(),
            values.into_tensor_arg(),output.clone().into_tensor_arg(),bag.pointer[0],bag.column[0],bag.value[0]);
        output
    }
    fn slot_sum(table:CubeTensor,ids:CubeTensor,lanes:usize)->CubeTensor {
        let table=into_contiguous(table);
        let ids=into_contiguous(ids);
        let output=empty_like(&table,slot_shape(&ids.shape(),&table.shape()));
        let (count,dim)=grid(&output,output.meta.num_elements());
        slot_kernel::launch(&output.client,count,dim,table.into_tensor_arg(),ids.into_tensor_arg(),
            output.clone().into_tensor_arg(),lanes);
        output
    }
    fn slot_backward(table:CubeTensor,ids:CubeTensor,grad:CubeTensor,lanes:usize)->CubeTensor {
        let ids=into_contiguous(ids);
        let grad=into_contiguous(grad);
        let output=burn_cubecl::ops::numeric::zeros_client(table.client.clone(),table.device.clone(),table.shape(),table.dtype);
        let (count,dim)=grid(&grad,grad.meta.num_elements());
        slot_backward_kernel::launch(&output.client,count,dim,ids.into_tensor_arg(),grad.into_tensor_arg(),
            output.clone().into_tensor_arg(),lanes);
        output
    }
}

impl<B:RelationBackend,C:CheckpointStrategy> RelationBackend for Autodiff<B,C> {
    fn relation_sum(state:FloatTensor<Self>,types:FloatTensor<Self>,gates:FloatTensor<Self>,indices:IntTensor<Self>,
        weights:FloatTensor<Self>,lists:Lists)->FloatTensor<Self> {
        #[derive(Debug)]
        struct RelationBackward;
        impl<B:RelationBackend> Backward<B,3> for RelationBackward {
            type State=(NodeId,NodeId,NodeId,IntTensor<B>,FloatTensor<B>,Lists);
            fn backward(self,ops:Ops<Self::State,3>,grads:&mut Gradients,checkpointer:&mut Checkpointer) {
                let [state_node,type_node,gate_node]=ops.parents;
                let (state_id,type_id,gate_id,indices,weights,lists)=ops.state;
                let state:FloatTensor<B>=checkpointer.retrieve_node_output(state_id);
                let types:FloatTensor<B>=checkpointer.retrieve_node_output(type_id);
                let gates:FloatTensor<B>=checkpointer.retrieve_node_output(gate_id);
                let grad=grads.consume::<B>(&ops.node);
                let (lanes,split)=(state.shape()[0],state.shape().num_elements());
                let shape=types.shape();
                let (rows,h)=(shape[0],shape[1]);
                let state_shape=state.shape();
                // One pass yields the state gradient and both parameter gradients.
                let packed=B::relation_backward(state,types,gates,indices,weights,grad,lists);
                let part=|range:Slice|B::float_slice(packed.clone(),&[range]);
                if let Some(node)=state_node {
                    grads.register::<B>(node.id,B::float_reshape(part(Slice::new(0,Some(split as isize),1)),state_shape));
                }
                if type_node.is_none() && gate_node.is_none() {return;}
                // [b, rows, 2h] partials summed over lanes.
                let partial=B::float_reshape(part(Slice::new(split as isize,None,1)),Shape::new([lanes,rows,2*h]));
                let summed=B::float_reshape(B::float_sum_dim(partial,0),Shape::new([rows,2*h]));
                let half=|start:usize|B::float_slice(summed.clone(),
                    &[Slice::new(0,None,1),Slice::new(start as isize,Some((start+h) as isize),1)]);
                if let Some(node)=type_node {grads.register::<B>(node.id,half(0));}
                if let Some(node)=gate_node {
                    grads.register::<B>(node.id,B::float_reshape(B::float_sum_dim(half(h),1),Shape::new([rows])));
                }
            }
        }
        match RelationBackward.prepare::<C>([state.node(),types.node(),gates.node()]).compute_bound().stateful() {
            OpsKind::Tracked(mut prep)=>{
                let state_id=prep.checkpoint(&state);
                let type_id=prep.checkpoint(&types);
                let gate_id=prep.checkpoint(&gates);
                let output=B::relation_sum(state.primitive().clone(),types.primitive().clone(),gates.primitive().clone(),
                    indices.clone(),weights.primitive().clone(),lists);
                prep.finish((state_id,type_id,gate_id,indices,weights.into_primitive(),lists),output)
            }
            OpsKind::UnTracked(prep)=>prep.finish(B::relation_sum(state.into_primitive(),types.into_primitive(),
                gates.into_primitive(),indices,weights.into_primitive(),lists)),
        }
    }
    // Derivatives are terminal first-order operations, like Burn's activation backward primitives.
    fn relation_backward(state:FloatTensor<Self>,types:FloatTensor<Self>,gates:FloatTensor<Self>,indices:IntTensor<Self>,
        weights:FloatTensor<Self>,grad:FloatTensor<Self>,lists:Lists)->FloatTensor<Self> {
        FloatTensor::<Self>::new(B::relation_backward(state.into_primitive(),types.into_primitive(),gates.into_primitive(),
            indices,weights.into_primitive(),grad.into_primitive(),lists))
    }
    fn bag_sum(table:FloatTensor<Self>,indices:IntTensor<Self>,values:FloatTensor<Self>,bag:Bag)->FloatTensor<Self> {
        #[derive(Debug)]
        struct BagBackward;
        impl<B:RelationBackend> Backward<B,1> for BagBackward {
            type State=(IntTensor<B>,FloatTensor<B>,Bag);
            fn backward(self,ops:Ops<Self::State,1>,grads:&mut Gradients,_:&mut Checkpointer) {
                let [table_node]=ops.parents;
                let (indices,values,bag)=ops.state;
                let grad=grads.consume::<B>(&ops.node);
                if let Some(node)=table_node {grads.register::<B>(node.id,B::bag_sum(grad,indices,values,bag.transposed()));}
            }
        }
        match BagBackward.prepare::<C>([table.node()]).compute_bound().stateful() {
            OpsKind::Tracked(prep)=>{
                let output=B::bag_sum(table.into_primitive(),indices.clone(),values.primitive().clone(),bag);
                prep.finish((indices,values.into_primitive(),bag),output)
            }
            OpsKind::UnTracked(prep)=>prep.finish(B::bag_sum(table.into_primitive(),indices,values.into_primitive(),bag)),
        }
    }
    fn slot_sum(table:FloatTensor<Self>,ids:IntTensor<Self>,lanes:usize)->FloatTensor<Self> {
        #[derive(Debug)]
        struct SlotBackward;
        impl<B:RelationBackend> Backward<B,1> for SlotBackward {
            type State=(FloatTensor<B>,IntTensor<B>,usize);
            fn backward(self,ops:Ops<Self::State,1>,grads:&mut Gradients,_:&mut Checkpointer) {
                let [table_node]=ops.parents;
                let (table,ids,lanes)=ops.state;
                let grad=grads.consume::<B>(&ops.node);
                if let Some(node)=table_node {grads.register::<B>(node.id,B::slot_backward(table,ids,grad,lanes));}
            }
        }
        match SlotBackward.prepare::<C>([table.node()]).compute_bound().stateful() {
            OpsKind::Tracked(prep)=>{
                let output=B::slot_sum(table.primitive().clone(),ids.clone(),lanes);
                prep.finish((table.into_primitive(),ids,lanes),output)
            }
            OpsKind::UnTracked(prep)=>prep.finish(B::slot_sum(table.into_primitive(),ids,lanes)),
        }
    }
    fn slot_backward(table:FloatTensor<Self>,ids:IntTensor<Self>,grad:FloatTensor<Self>,lanes:usize)->FloatTensor<Self> {
        FloatTensor::<Self>::new(B::slot_backward(table.into_primitive(),ids,grad.into_primitive(),lanes))
    }
}
