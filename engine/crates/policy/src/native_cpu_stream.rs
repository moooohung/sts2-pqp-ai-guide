use super::*;
use crate::native::weights::{PoolTotals,normalized};

fn add(target:&mut [f32],source:&[f32],weight:f32) {
    for (x,&y) in target.iter_mut().zip(source) {*x+=y*weight;}
}
pub(super) fn legacy(d:&NativeDecision,row:usize,encoded:&[f32],totals:&PoolTotals,
    context:&mut [f32],owners:&mut [f32]) {
    if !d.legacy_member(row) {return;}
    let mass=d.pool_mass(row);
    if mass==0 {return;}
    add(context,encoded,normalized(mass,totals.legacy));
    let owner=d.owners.get(row).copied().unwrap_or(0) as usize;
    if owner>0 {
        let h=encoded.len();
        add(&mut owners[owner*h..][..h],encoded,normalized(mass,totals.owners[owner]));
    }
}
impl CpuPolicy {
    pub(super) fn stream_forward(&self,d:&NativeDecision,w:&mut CpuWorkspace,v2:Option<&CpuRelationalPolicy>) {
        let Some(stream)=&d.streamed else {return;};
        let h=self.h;
        let limit=w.cache_limit();
        w.stream_row.resize(h,0.);
        // Round-1 fact entities, kept only when a second round reads them.
        let round2=v2.and_then(|v2|v2.descriptors.as_ref()).is_some_and(|x|x.round2!=0.);
        w.v7_facts.clear();
        if round2 {w.v7_facts.resize(h,0.);}
        for input in &stream.rows {
            let totals=input.pool_totals();
            for (row,feature) in input.rows.iter().enumerate() {
                self.encode_cached(feature,&mut w.input,&mut w.stream_row,&mut w.encoded,&mut w.encodings,limit);
                if round2 {w.v7_facts.extend_from_slice(&w.stream_row);}
                legacy(input,row,&w.stream_row,&totals,&mut w.context,&mut w.owners);
                let group=input.groups[row] as usize;
                if v2.is_some() && group>0 {
                    add(&mut w.v2_pools[(group-1)*h..][..h],&w.stream_row,
                        normalized(input.message_mass(row),totals.groups[group]));
                }
            }
        }
        let Some(v2)=v2 else {return;};
        for edge in &stream.edges {
            let input=&edge.input;
            let totals=input.pool_totals();
            w.stream_state.resize((input.rows.len()+1)*h,0.);w.stream_state[..h].fill(0.);
            w.stream_keys.clear();
            for (row,feature) in input.rows.iter().enumerate() {
                let key=self.encode_cached(feature,&mut w.input,
                    &mut w.stream_state[(row+1)*h..][..h],&mut w.encoded,&mut w.encodings,limit);
                w.stream_keys.push(key);
            }
            let cache=(w.reuse>0).then_some((&mut w.messages,w.stream_keys.as_slice(),limit));
            v2.children.forward(input,&w.stream_state,&mut w.stream_messages,
                &mut w.stream_scratch,&mut w.stream_degree,cache);
            for (row,&main) in edge.main.iter().enumerate() {
                let values=&w.stream_messages[(row+1)*h..][..h];
                if main>0 {add(&mut w.v2_state[main*h..][..h],values,1.);}
                else {
                    if round2 {add(&mut w.v7_facts[edge.facts[row]*h..][..h],values,1.);}
                    let group=input.groups[row] as usize;
                    if group>0 {add(&mut w.v2_pools[(group-1)*h..][..h],values,
                        normalized(input.message_mass(row),totals.groups[group]));}
                }
            }
        }
    }
    /// Second round over the streamed edges: messages into main rows go to `w.v7_round`
    /// (gated with the main round), the facts' share goes to the pools, gated here.
    /// `w.v2_state` holds the main round-1 entities.
    pub(super) fn stream_round2(&self,d:&NativeDecision,w:&mut CpuWorkspace,block:&relations::CpuChildAggregation,gate:f32) {
        let Some(stream)=&d.streamed else {return;};
        let h=self.h;
        for edge in &stream.edges {
            let input=&edge.input;
            let totals=input.pool_totals();
            w.stream_state.resize((input.rows.len()+1)*h,0.);w.stream_state[..h].fill(0.);
            for (row,(&main,&fact)) in edge.main.iter().zip(&edge.facts).enumerate() {
                let source=if main>0 {&w.v2_state[main*h..][..h]}else{&w.v7_facts[fact*h..][..h]};
                w.stream_state[(row+1)*h..][..h].copy_from_slice(source);
            }
            block.forward(input,&w.stream_state,&mut w.stream_messages,&mut w.stream_scratch,&mut w.stream_degree,None);
            for (row,&main) in edge.main.iter().enumerate() {
                let values=&w.stream_messages[(row+1)*h..][..h];
                if main>0 {add(&mut w.v7_round[main*h..][..h],values,1.);}
                else {
                    let group=input.groups[row] as usize;
                    if group>0 {add(&mut w.v2_pools[(group-1)*h..][..h],values,
                        gate*normalized(input.message_mass(row),totals.groups[group]));}
                }
            }
        }
    }
}
