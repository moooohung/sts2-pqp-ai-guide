use super::*;
use crate::native_batch::NativeBatch;
use std::time::Instant;

fn measure(device:&Device,repeats:usize,mut forward:impl FnMut()->Tensor<1>)->serde_json::Value {
    let (mut fwd,mut bwd,mut host)=(Vec::new(),Vec::new(),[0f64;2]);
    for iteration in 0..repeats+2 {
        device.sync().unwrap();
        let start=Instant::now();
        let loss=forward();
        // Host time until the call returns, before waiting for the device.
        let host_forward=start.elapsed().as_secs_f64()*1000.;
        device.sync().unwrap();
        let forward_ms=start.elapsed().as_secs_f64()*1000.;
        let start=Instant::now();
        let gradients=loss.backward();
        let host_backward=start.elapsed().as_secs_f64()*1000.;
        device.sync().unwrap();
        let backward_ms=start.elapsed().as_secs_f64()*1000.;
        drop(gradients);
        if iteration>=2 {fwd.push(forward_ms);bwd.push(backward_ms);host[0]+=host_forward;host[1]+=host_backward;}
    }
    let mean=|xs:&[f64]|xs.iter().sum::<f64>()/xs.len() as f64;
    serde_json::json!({"forward_ms":mean(&fwd),"backward_ms":mean(&bwd),
        "host_forward_ms":host[0]/repeats as f64,"host_backward_ms":host[1]/repeats as f64,
        "total_ms":mean(&fwd)+mean(&bwd),"forward_samples_ms":fwd,"backward_samples_ms":bwd})
}

impl NativePolicy {
    /// Intrusive component timings, including input gradients but excluding
    /// upstream graphs and Adam. No profiling hook runs in normal inference.
    pub fn profile_components(&self,p:&NativeBatch,repeats:usize)->serde_json::Value {
        assert!(repeats>0 && repeats<=16);
        let v2=self.v2.as_ref().expect("component profiling requires a relational policy");
        let device=self.embedding.weight.val().device().autodiff();
        let h=self.hidden;
        let frozen=self.valid();
        let all=frozen.encode_packed(p).reshape([p.b,p.r+p.k,h]);
        let state=Tensor::cat(vec![Tensor::<3>::zeros([p.b,1,h],&all.device()),
            all.clone().slice([0..p.b,0..p.r,0..h])],1);
        let candidates=all.clone().slice([0..p.b,p.r..p.r+p.k,0..h]);
        let entities=frozen.v2.as_ref().unwrap().children.forward(p,state.clone())+state.clone();
        let pools=v2.pools(p,entities.clone());
        let leaf=|x:Tensor<3>|x.autodiff().detach().require_grad();
        let mut result=serde_json::Map::new();
        result.insert("encoder".into(),measure(&device,repeats,||self.encode_packed(p).sum()));
        result.insert("legacy_actor_critic".into(),measure(&device,repeats,|| {
            let (_,_,scores,value)=self.baseline_packed(p,leaf(all.clone()),None);
            scores.sum()+value.sum()
        }));
        result.insert("relations".into(),measure(&device,repeats,||
            v2.children.forward(p,leaf(state.clone())).sum()));
        result.insert("pools".into(),measure(&device,repeats,||v2.pools(p,leaf(entities.clone())).sum()));
        result.insert("residual_actor".into(),measure(&device,repeats,|| {
            let features=v2.actor_features(p,leaf(candidates.clone()),leaf(state.clone()),
                leaf(entities.clone()),leaf(pools.clone()),None);
            v2.actor.forward(gelu(v2.actor_hidden.forward(features))).sum()
        }));
        result.insert("relational_critic".into(),measure(&device,repeats,||
            v2.value(v2.value_features(p,leaf(state.clone()),leaf(pools.clone()))).sum()));
        // Untracked forward kernels alone (no autodiff graph, no reduction), ten launches per sample.
        let plain=|run:&dyn Fn()->Tensor<3>| {
            let mut samples=Vec::new();
            for _ in 0..repeats+1 {
                frozen.embedding.weight.val().device().sync().unwrap();
                let start=Instant::now();
                for _ in 0..10 {drop(run());}
                frozen.embedding.weight.val().device().sync().unwrap();
                samples.push(start.elapsed().as_secs_f64()*100.);
            }
            serde_json::json!({"forward_ms":samples[1..].iter().sum::<f64>()/repeats as f64,"backward_ms":0.0})
        };
        result.insert("relations_plain".into(),plain(&||frozen.v2.as_ref().unwrap().children.forward(p,state.clone())));
        if let Some(descriptors)=&frozen.descriptors {
            result.insert("links_plain".into(),plain(&||descriptors.links.forward(p,state.clone())));
        }
        if let Some(descriptors)=&self.descriptors {
            // The descriptor blocks of OBS_FINAL_DESIGN §2.2/§4.2, each from leaf inputs.
            result.insert("descriptor_table".into(),measure(&device,repeats,||self.table().sum_dim(1).squeeze_dim::<1>(1)));
            result.insert("links".into(),measure(&device,repeats,||descriptors.links.forward(p,leaf(state.clone())).sum()));
            result.insert("round1_fused".into(),measure(&device,repeats,||
                relations::round(p,leaf(state.clone()),&v2.children,&descriptors.links,None).sum()));
            result.insert("second_round".into(),measure(&device,repeats,||
                descriptors.second_round(p,leaf(entities.clone()),None).0.sum()));
            result.insert("pick".into(),measure(&device,repeats,|| {
                let (subjects,targets)=descriptors.pick(p,leaf(entities.clone()));
                subjects.sum()+targets.sum()
            }));
            if let Some(extra)=frozen.stream_summaries(p,true) {
                result.insert("stream_round2".into(),measure(&device,repeats,|| {
                    let (main,pools)=self.stream_round2(p,leaf(entities.clone()),&extra,&descriptors.children2);
                    main.sum()+pools.sum()
                }));
            }
        }
        serde_json::Value::Object(result)
    }
}
