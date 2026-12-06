//! Unpadded f32 inference; weights are immutable, workspaces belong to lane workers.
use super::*;
use std::{collections::HashMap,sync::{Arc,Mutex,atomic::{AtomicBool,AtomicU64,Ordering}}};
static NEXT_POLICY:AtomicU64=AtomicU64::new(1);
#[path="native_cpu_stream.rs"]
mod stream;
static PROFILE_ENABLED:AtomicBool=AtomicBool::new(false);
static CPU_PROFILES:Mutex<Vec<Arc<CpuForwardProfile>>>=Mutex::new(Vec::new());
const CPU_COMPONENTS:[&str;6]=["state_baseline","relations","pools_critic","candidate_baseline","residual_actor","normalize"];
struct CpuForwardProfile {id:u64,relational:bool,calls:AtomicU64,nanos:AtomicU64,components:[AtomicU64;6]}
struct CpuComponentTimer {last:Option<std::time::Instant>,nanos:[u64;6]}
impl CpuComponentTimer {
    fn mark(&mut self,component:usize) {
        if let Some(last)=self.last {
            let now=std::time::Instant::now();
            self.nanos[component]+=now.duration_since(last).as_nanos() as u64;
            self.last=Some(now);
        }
    }
}
/// Cache identity of an encoding a full cache did not store; no message touching it is cached.
pub(super) const UNCACHED:u32=u32::MAX;
/// Appends `values`, growing `storage` to at most `bound` floats; callers keep
/// `storage.len()+values.len() <= bound` (an unbounded cache passes `usize::MAX`).
pub(super) fn push_bounded(storage:&mut Vec<f32>,values:&[f32],bound:usize) {
    let needed=storage.len()+values.len();
    if needed>storage.capacity() {
        storage.reserve_exact(storage.capacity().saturating_mul(2).min(bound).max(needed)-storage.len());
    }
    storage.extend_from_slice(values);
}
#[derive(PartialEq,Eq,Hash)]
struct FeatureKey {
    ids:[u32;ID_LANES+2], numbers:[u32;NUMERIC_LANES], ip:u16, fp:u16, flags:u64, present:u64,
}
impl From<&Features> for FeatureKey {
    fn from(f:&Features)->Self {
        Self{ids:f.ids.map(|id|((id.namespace as u32)<<16)|id.value as u32),
            numbers:f.numbers.map(f32::to_bits),ip:f.ip,fp:f.fp,flags:f.flags,present:f.present}
    }
}

struct Dense { weight:Vec<f32>, bias:Vec<f32>, input:usize, output:usize }
impl Dense {
    fn copy(layer:&Linear)->Self {
        let [input,output]=layer.weight.val().dims();
        Self{weight:layer.weight.val().into_data().try_to_vec().unwrap(),
            bias:layer.bias.as_ref().map(|x|x.val().into_data().try_to_vec().unwrap())
                .unwrap_or_else(||vec![0.;output]),input,output}
    }
    fn forward(&self,input:&[f32],output:&mut [f32]) {
        assert_eq!(input.len(),self.input);
        output.fill(0.);
        #[cfg(target_arch="x86_64")]
        if self.output>=32 && std::is_x86_feature_detected!("avx2") {
            // Feature detection guards the only unsafe entry. No FMA: keep the
            // scalar input-order multiply/add rounding exactly, in f32.
            unsafe {self.avx2(input,output);}
        }else{self.scalar(input,output);}
        #[cfg(not(target_arch="x86_64"))]
        self.scalar(input,output);
        // Burn Linear adds its bias after the matrix product. Starting the
        // reduction from bias loses it under cancellation (2^24 + 1 - 2^24).
        for (y,&bias) in output.iter_mut().zip(&self.bias) {*y+=bias;}
    }
    fn block(&self,rows:std::ops::Range<usize>,bias:bool)->Self {
        Self {weight:self.weight[rows.start*self.output..rows.end*self.output].to_vec(),
            bias:if bias {self.bias.clone()}else{vec![0.;self.output]},input:rows.len(),output:self.output}
    }
    fn scalar(&self,input:&[f32],output:&mut [f32]) {
        // Input-major Burn layout: contiguous output channels vectorize at h=128/256.
        for (&x,row) in input.iter().zip(self.weight.chunks_exact(self.output)) {
            for (y,&w) in output.iter_mut().zip(row) {*y+=x*w;}
        }
    }
    #[cfg(target_arch="x86_64")]
    #[target_feature(enable="avx2")]
    unsafe fn avx2(&self,input:&[f32],output:&mut [f32]) {
        use std::arch::x86_64::*;
        // Four output vectors stay in registers throughout the reduction.
        // Every load is in bounds: the tail uses scalar indexed channels.
        unsafe {
            let end=self.output/32*32;
            for column in (0..end).step_by(32) {
                let dst=output.as_mut_ptr().add(column);
                let (mut a,mut b,mut c,mut d)=(_mm256_loadu_ps(dst),_mm256_loadu_ps(dst.add(8)),
                    _mm256_loadu_ps(dst.add(16)),_mm256_loadu_ps(dst.add(24)));
                for (i,&x) in input.iter().enumerate() {
                    let x=_mm256_set1_ps(x);
                    let row=self.weight.as_ptr().add(i*self.output+column);
                    a=_mm256_add_ps(a,_mm256_mul_ps(x,_mm256_loadu_ps(row)));
                    b=_mm256_add_ps(b,_mm256_mul_ps(x,_mm256_loadu_ps(row.add(8))));
                    c=_mm256_add_ps(c,_mm256_mul_ps(x,_mm256_loadu_ps(row.add(16))));
                    d=_mm256_add_ps(d,_mm256_mul_ps(x,_mm256_loadu_ps(row.add(24))));
                }
                _mm256_storeu_ps(dst,a);_mm256_storeu_ps(dst.add(8),b);
                _mm256_storeu_ps(dst.add(16),c);_mm256_storeu_ps(dst.add(24),d);
            }
            for column in end..self.output {
                for (i,&x) in input.iter().enumerate() {output[column]+=x*self.weight[i*self.output+column];}
            }
        }
    }
}
pub(super) fn activate(values:&mut [f32]) {
    // Fixed arithmetic on every target keeps the browser's policy bits identical.
    for x in values {
        let z=(*x/std::f32::consts::SQRT_2).abs();
        let t=1.0/(1.0+0.3275911*z);
        let p=((((1.0614054*t-1.4531521)*t+1.4214138)*t-0.28449672)*t+0.2548296)*t;
        let erf=1.0-p*crate::deterministic_math::expf(-z*z);
        let erf=if *x<0. {-erf}else{erf};
        *x=0.5**x*(1.0+erf);
    }
}
pub(super) struct SourceV7CpuLayout {
    pub(super) row_lookup:Vec<i32>,
    pub(super) flag_bits:Vec<u64>,
}
pub struct CpuPolicy {
    identity:u64,
    /// The gathered table: E, or E + M·E for a descriptor (v7) policy.
    embedding:Vec<f32>, offsets:Vec<usize>, width:usize, h:usize,
    /// Weight of the id in the last detail lane (1 before v7).
    slot_gate:f32,
    encoder:Dense, actor_hidden:Dense, actor:Dense, critic:Dense,
    joint:bool,
    v1_lookup:Option<&'static [i32]>,
    source_v7:Option<SourceV7CpuLayout>,
    v2:Option<CpuRelationalPolicy>,
    profile:Option<Arc<CpuForwardProfile>>,
}
struct CpuRelationalPolicy {
    children:relations::CpuChildAggregation,
    actor_blocks:[Dense;4], actor:Dense, critic_hidden:Dense, critic:Dense,
    descriptors:Option<CpuDescriptors>,
}
/// v7 link block, second round and fan-out; a zero gate skips its block (it adds exactly zero).
struct CpuDescriptors {
    links:relations::CpuChildAggregation,
    children2:relations::CpuChildAggregation,
    links2:relations::CpuChildAggregation,
    round2:f32,
    fanout:f32,
}
#[derive(Default)]
pub struct CpuWorkspace {
    owner:u64, reuse:usize, keys:Vec<u32>, stream_keys:Vec<u32>, messages:relations::MessageCache,
    encoded:HashMap<FeatureKey,usize>, encodings:Vec<f32>,
    input:Vec<f32>, state:Vec<f32>, context:Vec<f32>, candidate:Vec<f32>,
    actor_input:Vec<f32>, actor_hidden:Vec<f32>, pub logp:Vec<f32>,
    pub logits:Vec<f32>,
    owners:Vec<f32>,
    v2_input:Vec<f32>, v2_hidden:Vec<f32>,
    v2_pools:Vec<f32>,
    v2_state:Vec<f32>, v2_message:Vec<f32>, v2_degree:Vec<u64>,
    v2_projected:[Vec<bool>;3],
    v2_sources:Vec<f32>,v2_targets:Vec<f32>,v2_contexts:Vec<f32>,
    v7_messages:Vec<f32>,v7_round:Vec<f32>,v7_fan:Vec<f32>,v7_projected:Vec<f32>,v7_facts:Vec<f32>,
    projection:Option<Box<CpuWorkspace>>,
    stream_state:Vec<f32>,stream_messages:Vec<f32>,
    stream_scratch:Vec<f32>,stream_degree:Vec<u64>,stream_row:Vec<f32>,
}
impl CpuWorkspace {
    /// Keeps exact feature encodings and relation messages of one policy across
    /// decisions (consecutive states share most rows). Each cache holds at most
    /// `limit` entries and `limit` hidden-width values at every point, also inside one
    /// decision: once full, further encodings and messages are computed but not stored,
    /// and both caches are emptied at the next decision boundary. Default workspaces
    /// (browser, advisor) keep per-decision storage.
    pub fn reusing(limit:usize)->Self {Self{reuse:limit,..Self::default()}}
    /// Most entries a cache may hold during this workspace's next decision.
    fn cache_limit(&self)->usize {if self.reuse==0 {usize::MAX}else{self.reuse}}
    /// Feature cache entries, value capacity (floats) and table capacity, then the same for messages;
    /// each the larger of this workspace and its projection workspace.
    #[cfg(test)]
    pub(super) fn cache_footprint(&self)->[usize;6] {
        let [entries,values,slots]=self.messages.footprint();
        let own=[self.encoded.len(),self.encodings.capacity(),self.encoded.capacity(),entries,values,slots];
        match self.projection.as_deref() {
            Some(nested)=>{let nested=nested.cache_footprint();std::array::from_fn(|i|own[i].max(nested[i]))}
            None=>own,
        }
    }
    pub fn allocation_stats(&self,hidden:usize)->serde_json::Value {
        let floats=[&self.input,&self.state,&self.context,&self.candidate,&self.actor_input,&self.encodings,
            &self.actor_hidden,&self.logp,&self.logits,&self.owners,&self.v2_input,&self.v2_hidden,
            &self.v2_pools,&self.v2_state,&self.v2_message,&self.v2_sources,&self.v2_targets,
            &self.v2_contexts,&self.v7_messages,&self.v7_round,&self.v7_fan,&self.v7_projected,&self.v7_facts,
            &self.stream_state,&self.stream_messages,&self.stream_scratch,&self.stream_row];
        let scratch=floats.iter().map(|v|v.capacity()*std::mem::size_of::<f32>()).sum::<usize>()
            +(self.v2_degree.capacity()+self.stream_degree.capacity())*std::mem::size_of::<u64>()
            +self.v2_projected.iter().map(|v|v.capacity()).sum::<usize>();
        serde_json::json!({"scratch_bytes":scratch,"state_rows":self.state.len()/hidden,
            "stream_state_rows":self.stream_state.len()/hidden,
            "feature_cache_entries":self.encoded.len(),"feature_cache_value_bytes":self.encodings.len()*4,
            "message_cache_entries":self.messages.len(),"message_cache_value_bytes":self.messages.value_bytes(),
            "projection":self.projection.as_ref().map(|w|w.allocation_stats(hidden))})
    }
}
impl CpuPolicy {
    /// Opt-in timers for subsequent actor snapshots; normal inference has no clock reads.
    pub fn enable_profiling(enabled:bool) {
        PROFILE_ENABLED.store(enabled,Ordering::Relaxed);
        if !enabled {CPU_PROFILES.lock().unwrap().clear();}
    }
    pub fn take_profile()->serde_json::Value {
        let mut rows=Vec::new();
        CPU_PROFILES.lock().unwrap().retain(|profile| {
            let calls=profile.calls.swap(0,Ordering::Relaxed);
            let nanos=profile.nanos.swap(0,Ordering::Relaxed);
            let components=CPU_COMPONENTS.into_iter().zip(&profile.components).map(|(name,timer)|
                (name,timer.swap(0,Ordering::Relaxed) as f64/1e9)).collect::<std::collections::BTreeMap<_,_>>();
            if calls>0 {rows.push(serde_json::json!({"policy_id":profile.id,"relational":profile.relational,
                "calls":calls,"worker_seconds":nanos as f64/1e9,"microseconds_per_call":nanos as f64/calls as f64/1e3,
                "component_worker_s":components}));}
            Arc::strong_count(profile)>1
        });
        serde_json::Value::Array(rows)
    }
    /// The only device readbacks: once per policy version, never inside a lane.
    pub fn copy_from(model:&NativePolicy)->Self {
        let v1_lookup=(!model.is_v2()).then(manifest::v1_lookup);
        Self::copy_with_table(model,model.cpu_table(),v1_lookup,None)
    }
    pub(super) fn from_source_v7(model:&NativePolicy,embedding:Vec<f32>,layout:SourceV7CpuLayout)->Self {
        Self::copy_with_table(model,embedding,None,Some(layout))
    }
    fn copy_with_table(model:&NativePolicy,embedding:Vec<f32>,v1_lookup:Option<&'static [i32]>,
        source_v7:Option<SourceV7CpuLayout>)->Self {
        let mut offset=0;
        let offsets=REGISTRIES.iter().map(|r|{let old=offset;offset+=r.count;old}).collect();
        let identity=NEXT_POLICY.fetch_add(1,Ordering::Relaxed);
        let profile=PROFILE_ENABLED.load(Ordering::Relaxed).then(|| {
            let metrics=Arc::new(CpuForwardProfile {id:identity,relational:model.is_v2(),
                calls:AtomicU64::new(0),nanos:AtomicU64::new(0),components:std::array::from_fn(|_|AtomicU64::new(0))});
            CPU_PROFILES.lock().unwrap().push(metrics.clone());metrics
        });
        let scalar=|p:&burn::module::Param<Tensor<1>>|p.val().into_data().try_to_vec::<f32>().unwrap()[0];
        Self{identity,profile,
            embedding,
            offsets,width:crate::native_batch::embedding_width(),h:model.hidden,
            slot_gate:model.descriptors.as_ref().map_or(1.,|d|scalar(&d.slot_gate)),
            v1_lookup,source_v7,
            encoder:Dense::copy(&model.encoder),actor_hidden:Dense::copy(&model.actor_hidden),
            actor:Dense::copy(&model.actor),critic:Dense::copy(&model.critic),joint:model.is_joint(),
            v2:model.v2.as_ref().map(|v2| {
                let h=model.hidden;
                let actor=Dense::copy(&v2.actor_hidden);
                CpuRelationalPolicy {
                children:relations::CpuChildAggregation::copy_from(&v2.children),
                actor_blocks:[actor.block(0..h,false),actor.block(h..2*h,false),
                    actor.block(2*h..3*h,false),actor.block(3*h..8*h+4,true)],
                actor:Dense::copy(&v2.actor),
                critic_hidden:Dense::copy(&v2.critic_hidden),critic:Dense::copy(&v2.critic),
                descriptors:model.descriptors.as_ref().map(|d|CpuDescriptors {
                    links:relations::CpuChildAggregation::copy_links(&d.links),
                    children2:relations::CpuChildAggregation::copy_from(&d.children2),
                    links2:relations::CpuChildAggregation::copy_links(&d.links2),
                    round2:scalar(&d.round2),fanout:scalar(&d.fanout)})}})}
    }
    fn encode(&self,f:&Features,input:&mut [f32],out:&mut [f32]) {
        input.fill(0.);
        for (slot,id) in f.ids.iter().enumerate() {
            if id.value==0 {continue;}
            let row=self.offsets[id.namespace as usize-1]+id.value as usize;
            let row=if let Some(v7)=&self.source_v7 {v7.row_lookup[row] as usize}
                else {self.v1_lookup.map_or(row,|lookup|lookup[row] as usize)};
            if row==0 {continue;}
            let embedding=&self.embedding[row*self.width..][..self.width];
            if slot+1==f.ids.len() && self.slot_gate!=1. {
                for (x,&w) in input[..self.width].iter_mut().zip(embedding) {*x+=w*self.slot_gate;}
            }else{
                for (x,&w) in input[..self.width].iter_mut().zip(embedding) {*x+=w;}
            }
        }
        let fresh=f.new_lanes();
        let lanes=|input:&mut [f32],column:&mut usize,mask:u16| for lane in 0..NUMERIC_LANES {
            let i=f.ip&mask&(1<<lane)!=0;let p=f.fp&mask&(1<<lane)!=0;
            input[*column..*column+4].copy_from_slice(&[
                if i {f.numbers[lane]}else{0.},if p {f.numbers[lane]}else{0.},
                u8::from(i) as f32,u8::from(p) as f32]);
            *column+=4;
        };
        let mut column=self.width;
        lanes(input,&mut column,!fresh);
        if let Some(v7)=&self.source_v7 {
            for &bit in &v7.flag_bits {
                input[column]=u8::from(f.flags&f.present&bit!=0) as f32;
                input[column+1]=u8::from(f.present&bit!=0) as f32;
                column+=2;
            }
        } else {
            for flag in Flag::ALL {
                input[column]=u8::from(f.flags&f.present&flag.bit()!=0) as f32;
                input[column+1]=u8::from(f.present&flag.bit()!=0) as f32;
                column+=2;
            }
        }
        if self.v1_lookup.is_none() {lanes(input,&mut column,fresh);}
        self.encoder.forward(input,out);activate(out);
    }
    /// Returns the encoding's cache identity (zero is the absent-handle row), or
    /// `UNCACHED` when the cache already holds `limit` entries.
    fn encode_cached(&self,f:&Features,input:&mut [f32],out:&mut [f32],
        cache:&mut HashMap<FeatureKey,usize>,values:&mut Vec<f32>,limit:usize)->u32 {
        let key=FeatureKey::from(f);
        if let Some(&offset)=cache.get(&key) {
            out.copy_from_slice(&values[offset..][..self.h]);
            return (offset/self.h+1) as u32;
        }
        self.encode(f,input,out);
        if cache.len()>=limit {return UNCACHED;}
        let offset=values.len();
        cache.insert(key,offset);
        push_bounded(values,out,limit.saturating_mul(self.h));
        (offset/self.h+1) as u32
    }
    /// Returns value; legal-only log probabilities are in the reusable workspace.
    pub fn forward(&self,d:&NativeDecision,w:&mut CpuWorkspace)->f32 {
        if self.v2.is_none() {
            if let Some(old)=d.projection.as_deref() {return self.forward_mode(old,w,false,true);}
        }
        self.forward_mode(d,w,true,true)
    }
    fn forward_mode(&self,d:&NativeDecision,w:&mut CpuWorkspace,residual:bool,profile:bool)->f32 {
        let started=self.profile.as_ref().filter(|_|profile).map(|_|std::time::Instant::now());
        let mut timing=CpuComponentTimer {last:started,nanos:[0;6]};
        let v2=self.v2.as_ref().filter(|_|residual);
        let projected=if residual {d.projection.as_deref()}else{None};
        let reuse=w.reuse;
        let projected_value=projected.map(|old|self.forward_mode(old,
            w.projection.get_or_insert_with(||Box::new(CpuWorkspace::reusing(reuse))),false,false));
        // Default workspaces cache only this decision's repeated features, retaining
        // storage rather than every feature and relation message a browser session saw.
        // Cached values are the exact bits a recomputation would produce.
        let limit=w.cache_limit();
        let h=self.h;
        if w.reuse==0 || w.owner!=self.identity || w.encoded.len()>=w.reuse || w.messages.len()>=w.reuse {
            // A projection workspace filled by an earlier policy would keep that policy's
            // width resident even while this policy's decisions carry no projection.
            if w.owner!=self.identity && projected.is_none() {w.projection=None;}
            w.encoded.clear();w.encodings.clear();w.messages.clear();w.owner=self.identity;
            // Capacity retained from a wider policy would exceed this policy's bound.
            if w.reuse>0 {
                w.encoded.shrink_to(limit);w.encodings.shrink_to(limit.saturating_mul(h));
                w.messages.shrink_to(limit,h);
            }
        }
        assert!(d.actors.is_empty() || self.joint, "team observations require a joint policy checkpoint");
        w.input.resize(self.encoder.input,0.);
        w.state.resize((d.rows.len()+1)*h,0.);w.state[..h].fill(0.);
        w.context.resize(h,0.);w.context.fill(0.);
        w.owners.resize((MAX_SEATS+1)*h,0.);w.owners.fill(0.);
        let totals=d.pool_totals();
        w.keys.clear();
        for (i,row) in d.rows.iter().enumerate() {
            let out=&mut w.state[(i+1)*h..][..h];
            let key=self.encode_cached(row,&mut w.input,out,&mut w.encoded,&mut w.encodings,limit);
            w.keys.push(key);
            stream::legacy(d,i,out,&totals,&mut w.context,&mut w.owners);
        }
        timing.mark(0);
        if let Some(v2)=v2 {
            let cache=(w.reuse>0).then_some((&mut w.messages,w.keys.as_slice(),limit));
            v2.children.forward(d,&w.state,&mut w.v2_state,&mut w.v2_message,&mut w.v2_degree,cache);
            if let Some(descriptors)=v2.descriptors.as_ref().filter(|x|!x.links.closed()) {
                let cache=(w.reuse>0).then_some((&mut w.messages,w.keys.as_slice(),limit));
                descriptors.links.forward(d,&w.state,&mut w.v7_messages,&mut w.v2_message,&mut w.v2_degree,cache);
                for (x,&y) in w.v2_state.iter_mut().zip(&w.v7_messages) {*x+=y;}
            }
            w.v2_pools.resize(3*h,0.);w.v2_pools.fill(0.);
        }
        self.stream_forward(d,w,v2);
        timing.mark(1);
        let mut value=[projected_value.unwrap_or(0.)];
        if projected.is_none() {self.critic.forward(&w.context,&mut value);}
        if let Some(v2)=v2 {
            for (x,&y) in w.v2_state.iter_mut().zip(&w.state) {*x+=y;}
            if let Some(descriptors)=v2.descriptors.as_ref().filter(|x|x.round2!=0.) {
                descriptors.children2.forward(d,&w.v2_state,&mut w.v7_round,&mut w.v2_message,&mut w.v2_degree,None);
                if !descriptors.links2.closed() {
                    descriptors.links2.forward(d,&w.v2_state,&mut w.v7_messages,&mut w.v2_message,&mut w.v2_degree,None);
                    for (x,&y) in w.v7_round.iter_mut().zip(&w.v7_messages) {*x+=y;}
                }
                self.stream_round2(d,w,&descriptors.children2,descriptors.round2);
                for (x,&y) in w.v2_state.iter_mut().zip(&w.v7_round) {*x+=y*descriptors.round2;}
            }
            for (row,&group) in d.groups.iter().enumerate() {
                if group==0 {continue;}
                let inv=super::weights::normalized(d.message_mass(row),totals.groups[group as usize]);
                for (x,&y) in w.v2_pools[(group as usize-1)*h..][..h].iter_mut()
                    .zip(&w.v2_state[(row+1)*h..][..h]) {*x+=y*inv;}
            }
            w.v2_input.resize(5*h+4,0.);w.v2_input.fill(0.);
            w.v2_input[..h].copy_from_slice(&w.state[d.direct.value_seat*h..][..h]);
            w.v2_input[h..2*h].copy_from_slice(&w.state[d.direct.global*h..][..h]);
            w.v2_input[2*h..5*h].copy_from_slice(&w.v2_pools);
            if let Some(ratios)=d.direct.ratios.get(d.direct.value_seat) {w.v2_input[5*h..].copy_from_slice(ratios);}
            w.v2_hidden.resize(h,0.);
            v2.critic_hidden.forward(&w.v2_input,&mut w.v2_hidden);activate(&mut w.v2_hidden);
            let mut residual=[0.];v2.critic.forward(&w.v2_hidden,&mut residual);
            value[0]+=residual[0];
            for values in [&mut w.v2_sources,&mut w.v2_targets,&mut w.v2_contexts] {values.resize(w.state.len(),0.);}
            for flags in &mut w.v2_projected {flags.resize(d.rows.len()+1,false);flags.fill(false);}
            timing.mark(2);
        }
        w.candidate.resize(h,0.);w.actor_input.resize(if self.joint {5*h}else{4*h},0.);
        w.actor_hidden.resize(h,0.);w.logp.resize(d.slots.len(),0.);
        let fanout=v2.and_then(|v2|v2.descriptors.as_ref()).map_or(0.,|x|x.fanout);
        let fan=if fanout!=0. {d.fan_out()}else{Vec::new()};
        let mut next_fan=0;
        timing.mark(0);
        for (i,candidate) in d.candidates.iter().enumerate() {
            self.encode_cached(candidate,&mut w.input,&mut w.candidate,&mut w.encoded,&mut w.encodings,limit);
            w.actor_input[..h].copy_from_slice(&w.candidate);
            w.actor_input[h..2*h].copy_from_slice(&w.context);
            w.actor_input[2*h..3*h].copy_from_slice(&w.state[d.sources[i]*h..][..h]);
            w.actor_input[3*h..4*h].copy_from_slice(&w.state[d.targets[i]*h..][..h]);
            if self.joint {
                let owner=d.actors.get(i).copied().unwrap_or(0) as usize;
                w.actor_input[4*h..5*h].copy_from_slice(&w.owners[owner*h..][..h]);
            }
            if projected.is_some() {w.logp[i]=w.projection.as_ref().unwrap().logits[i];}
            else {
                self.actor_hidden.forward(&w.actor_input,&mut w.actor_hidden);activate(&mut w.actor_hidden);
                self.actor.forward(&w.actor_hidden,&mut w.logp[i..i+1]);
            }
            timing.mark(3);
            if let Some(v2)=v2 {
                let seat=d.direct.seats.get(i).copied().unwrap_or(0);
                w.v2_hidden.resize(h,0.);
                v2.actor_blocks[0].forward(&w.candidate,&mut w.v2_hidden);
                // Factor the same linear map; shared context and repeated
                // endpoints need one product, not one per legal candidate.
                for (part,handle) in [d.sources[i],d.targets[i],seat].into_iter().enumerate() {
                    let values=match part {0=>&mut w.v2_sources,1=>&mut w.v2_targets,_=>&mut w.v2_contexts};
                    let projected=&mut values[handle*h..][..h];
                    if !w.v2_projected[part][handle] {
                        if part==2 {
                            w.v2_input.resize(5*h+4,0.);w.v2_input.fill(0.);
                            w.v2_input[..h].copy_from_slice(&w.state[seat*h..][..h]);
                            w.v2_input[h..2*h].copy_from_slice(&w.state[d.direct.global*h..][..h]);
                            w.v2_input[2*h..5*h].copy_from_slice(&w.v2_pools);
                            if let Some(ratios)=d.direct.ratios.get(seat) {w.v2_input[5*h..].copy_from_slice(ratios);}
                            v2.actor_blocks[3].forward(&w.v2_input,projected);
                        }else{
                            v2.actor_blocks[part+1].forward(&w.v2_state[handle*h..][..h],projected);
                        }
                        w.v2_projected[part][handle]=true;
                    }
                    for (x,&y) in w.v2_hidden.iter_mut().zip(projected.iter()) {*x+=y;}
                }
                // Target fan-out: the target block is linear, so it projects the mean separately.
                let start=next_fan;
                while next_fan<fan.len() && fan[next_fan].0==i {next_fan+=1;}
                if next_fan>start {
                    w.v7_fan.resize(h,0.);w.v7_fan.fill(0.);
                    for &(_,row,weight) in &fan[start..next_fan] {
                        for (x,&y) in w.v7_fan.iter_mut().zip(&w.v2_state[row*h..][..h]) {*x+=y*weight;}
                    }
                    w.v7_projected.resize(h,0.);
                    v2.actor_blocks[2].forward(&w.v7_fan,&mut w.v7_projected);
                    for (x,&y) in w.v2_hidden.iter_mut().zip(&w.v7_projected) {*x+=y*fanout;}
                }
                activate(&mut w.v2_hidden);
                let mut residual=[0.];v2.actor.forward(&w.v2_hidden,&mut residual);
                w.logp[i]+=residual[0];
            }
            timing.mark(4);
        }
        w.logits.clone_from(&w.logp);
        let max=w.logp.iter().copied().fold(f32::NEG_INFINITY,f32::max);
        let denominator=crate::deterministic_math::logf(w.logp.iter().map(|x|crate::deterministic_math::expf(*x-max)).sum::<f32>());
        for x in &mut w.logp {*x=(*x-max)-denominator;}
        timing.mark(5);
        if let Some(started)=started {
            let profile=self.profile.as_ref().unwrap();
            profile.nanos.fetch_add(started.elapsed().as_nanos() as u64,Ordering::Relaxed);
            for (counter,nanos) in profile.components.iter().zip(timing.nanos) {counter.fetch_add(nanos,Ordering::Relaxed);}
            profile.calls.fetch_add(1,Ordering::Relaxed);
        }
        value[0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profiling_counts_calls_without_changing_predictions() {
        let _guard=crate::RNG_TEST_LOCK.lock().unwrap();
        let model=NativePolicy::init_v2(8,&Device::flex());
        let mut cpu=CpuPolicy::copy_from(&model);
        let input=super::super::tests::public_observation(0.25);
        let mut workspace=CpuWorkspace::default();
        let expected=cpu.forward(&input,&mut workspace);
        let expected_logp=workspace.logp.clone();
        let metrics=Arc::new(CpuForwardProfile {id:NEXT_POLICY.fetch_add(1,Ordering::Relaxed),relational:true,
            calls:AtomicU64::new(0),nanos:AtomicU64::new(0),components:std::array::from_fn(|_|AtomicU64::new(0))});
        cpu.profile=Some(metrics.clone());
        for _ in 0..2 {
            assert_eq!(cpu.forward(&input,&mut workspace).to_bits(),expected.to_bits());
            assert_eq!(workspace.logp,expected_logp);
        }
        assert_eq!(metrics.calls.load(Ordering::Relaxed),2);
    }
    #[test]
    fn reusing_workspace_matches_fresh_bits_across_real_decisions_and_policy_changes() {
        use sts2_native_obs::{DecisionId,DecisionStatus};
        use sts2_sim::run::{RunManager,RunOptions,mp::Character};
        let _guard=crate::RNG_TEST_LOCK.lock().unwrap();
        let device=Device::flex();device.seed(20261109);
        let first=CpuPolicy::copy_from(&NativePolicy::init_v2(16,&device));
        let second=CpuPolicy::copy_from(&NativePolicy::init_v2(16,&device));
        let mut encoder=super::super::encoder_for_policy(true);
        let mut obs=Box::new(NativeObsV1::new());
        let mut next_seed=7u64;
        let new_game=|seed:u64|(RunManager::new_for_character(seed,RunOptions{ascension:10,saved_wongo_points:Some(0),
            ..RunOptions::default()},Character::Ironclad),DecisionId{episode:seed,generation:0,actor:0});
        let (mut game,mut id)=new_game(next_seed);
        let (mut large,mut small)=(CpuWorkspace::reusing(4096),CpuWorkspace::reusing(64));
        let (mut steps,mut carried)=(0,0);
        for step in 0..120 {
            encoder.encode_solo(&game,id,&mut obs).unwrap();
            if obs.view().unwrap().status!=DecisionStatus::Actionable {
                next_seed+=1;
                (game,id)=new_game(next_seed);
                encoder.encode_solo(&game,id,&mut obs).unwrap();
            }
            let view=obs.view().unwrap();
            assert_eq!(view.status,DecisionStatus::Actionable);
            let d=NativeDecision::from_view(view).unwrap();
            let policy=if step<40 {&first}else{&second};
            let mut fresh=CpuWorkspace::default();
            let expected=policy.forward(&d,&mut fresh);
            let bits=|w:&CpuWorkspace|w.logp.iter().chain(&w.logits).map(|p|p.to_bits()).collect::<Vec<_>>();
            let before=large.encoded.len();
            for w in [&mut large,&mut small] {
                assert_eq!(policy.forward(&d,w).to_bits(),expected.to_bits(),"value at decision {step}");
                assert_eq!(bits(w),bits(&fresh),"logits at decision {step}");
            }
            if step!=40 && large.encoded.len().checked_sub(before).is_some_and(|n|n<fresh.encoded.len()) {carried+=1;}
            assert!(small.encoded.len()<=64+fresh.encoded.len() && small.messages.len()<=64+2*d.relations.len()
                +d.streamed.as_ref().map_or(0,|s|s.edges.iter().map(|e|2*e.input.relations.len()).sum()));
            encoder.dispatch_solo(&mut game,&mut id,&mut obs,d.slots[step%d.slots.len()] as usize).unwrap();
            steps+=1;
        }
        assert!(steps>40 && carried*2>steps,"{carried} of {steps} decisions reused carried encodings");
    }
    #[test]
    fn blocked_dense_preserves_scalar_f32_bits_including_tails() {
        for output in [1,8,33,128,256] {
            let input=107;
            let dense=Dense{weight:(0..input*output).map(|i|((i*37%97) as f32-48.)/97.).collect(),
                bias:vec![0.17;output],input,output};
            let x:Vec<_>=(0..input).map(|i|(i as f32-53.)/29.).collect();
            let mut expected=vec![0.;output];dense.scalar(&x,&mut expected);
            for (y,&bias) in expected.iter_mut().zip(&dense.bias) {*y+=bias;}
            let mut actual=vec![0.;output];dense.forward(&x,&mut actual);
            assert_eq!(actual.iter().map(|v|v.to_bits()).collect::<Vec<_>>(),
                expected.iter().map(|v|v.to_bits()).collect::<Vec<_>>());
        }
    }
    #[test]
    fn bias_is_added_after_cancelling_products_for_scalar_and_simd_widths() {
        for output in [1,8,33,128,256] {
            let dense=Dense{weight:[vec![16777216.;output],vec![-16777216.;output]].concat(),
                bias:vec![1.;output],input:2,output};
            let mut actual=vec![0.;output];dense.forward(&[1.,1.],&mut actual);
            assert!(actual.iter().all(|v|v.to_bits()==1f32.to_bits()));
        }
    }
    #[test]
    fn plain_forward_matches_burn_ragged_realistic_widths_and_handles() {
        compare_parity(Device::flex(),"CPU",2e-5);
    }
    #[test]
    #[cfg(feature = "gpu")]
    #[ignore = "requires an explicitly authorized CUDA run"]
    fn plain_forward_matches_cuda_realistic_widths_and_handles() {
        compare_parity(Device::cuda(0),"CUDA",2e-4);
    }
    fn compare_parity(device:Device,backend:&str,tolerance:f32) {
        let _guard=crate::RNG_TEST_LOCK.lock().unwrap();
        for h in [8,128,256] {
          for relational in [false,true] {
            device.seed(20261030);
            let model=if relational {NativePolicy::init_v2(h,&device)}else{NativePolicy::init(h,&device)};
            let cpu=CpuPolicy::copy_from(&model);
            let input=||NativeDecision::from_view(super::super::v2_tests::observation().view().unwrap()).unwrap();
            let mut a=if relational {input()}else{super::super::tests::public_observation(-0.375)};
            a.sources[0]=1;a.targets[1]=2;
            a.rows[0].ids[2]=a.candidates[0].ids[1];
            a.rows[0].ids[3]=a.rows[0].ids[2];
            a.rows[0].ip=3;a.rows[0].fp=2;
            a.rows[0].numbers[0]=-3.;a.rows[0].numbers[1]=7.;
            a.rows[0].present=u64::MAX;a.rows[0].flags=0xa5;
            let mut b=if relational {input()}else{super::super::tests::public_observation(100.)};
            b.rows.extend(a.rows.clone());
            let packed=crate::native_batch::NativeHostBatch::pack(&[&a,&b]).upload(&device);
            let result=model.forward_packed(&packed);
            let k=result.logp.dims()[1];
            let lp=result.logp.into_data().try_to_vec::<f32>().unwrap();
            let values=result.value.into_data().try_to_vec::<f32>().unwrap();
            let mut workspace=CpuWorkspace::default();
            let (mut max_value,mut max_logp)=(0f32,0f32);
            for (i,d) in [&a,&b].into_iter().enumerate() {
                let value=cpu.forward(d,&mut workspace);
                max_value=max_value.max((value-values[i]).abs());
                assert!((value-values[i]).abs()<tolerance,"h={h}: value {value} vs {}",values[i]);
                for (j,&p) in workspace.logp.iter().enumerate() {
                    max_logp=max_logp.max((p-lp[i*k+j]).abs());
                    assert!((p-lp[i*k+j]).abs()<tolerance,"h={h}: logp {p} vs {}",lp[i*k+j]);
                }
                assert!((workspace.logp.iter().map(|p|p.exp()).sum::<f32>()-1.).abs()<1e-5);
            }
            eprintln!("actor_parity backend={backend} relational={relational} hidden={h} max_abs_value={max_value:e} max_abs_logp={max_logp:e} tolerance={tolerance:e}");
            // Reusing the workspace with different weights cannot reuse cached encodings.
            device.seed(99);
            let other=if relational {NativePolicy::init_v2(h,&device)}else{NativePolicy::init(h,&device)};
            let other_cpu=CpuPolicy::copy_from(&other);
            let expected=other.forward(&[&a],&device).value.into_data().try_to_vec::<f32>().unwrap()[0];
            let actual=other_cpu.forward(&a,&mut workspace);
            assert!((actual-expected).abs()<tolerance);
          }
        }
    }
}
