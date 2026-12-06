use super::*;
use crate::native_batch::{NativeHostBatch, SourcePackedLayout};
use std::sync::Arc;

pub(super) fn descriptor_table(source:&NativePolicy,entries:&[(usize,usize,f32)],device:&Device)->Tensor<2> {
    let table=source.embedding.weight.val();
    let rows=table.dims()[0];
    #[cfg(feature="gpu")]
    if relations::cube(device) {
        let nnz=entries.len();
        let bag=relations::Bag {pointer:[0,rows+1+nnz],column:[rows+1,2*(rows+1)+nnz],value:[0,nnz]};
        let (mut indices,mut values)=(Vec::new(),Vec::new());
        for reverse in [false,true] {
            let mut pointer=vec![0i32;rows+1];
            for &(model,atom,_) in entries {pointer[(if reverse {atom}else{model})+1]+=1;}
            for row in 0..rows {pointer[row+1]+=pointer[row];}
            let mut positions=pointer.clone();
            let (mut column,mut weights)=(vec![0i32;nnz],vec![0.;nnz]);
            for &(model,atom,weight) in entries {
                let (key,other)=if reverse {(atom,model)}else{(model,atom)};
                let position=&mut positions[key];
                column[*position as usize]=other as i32;
                weights[*position as usize]=weight;
                *position+=1;
            }
            indices.extend(pointer);indices.extend(column);values.extend(weights);
        }
        let (ni,nv)=(indices.len(),values.len());
        return relations::bag_sum(table,
            Tensor::from_data(TensorData::new(indices,[ni]),device),
            Tensor::from_data(TensorData::new(values,[nv]),device),bag);
    }
    let mut columns=entries.iter().map(|&(_,atom,_)|atom).collect::<Vec<_>>();
    columns.sort_unstable();columns.dedup();
    let mut matrix=vec![0.;rows*columns.len()];
    for &(row,atom,weight) in entries {
        matrix[row*columns.len()+columns.binary_search(&atom).unwrap()]+=weight;
    }
    let atoms=Tensor::<1,Int>::from_data(TensorData::new(
        columns.iter().map(|&i|i as i32).collect::<Vec<_>>(),[columns.len()]),device);
    let matrix=Tensor::<2>::from_data(TensorData::new(matrix,[rows,columns.len()]),device);
    table.clone()+matrix.matmul(table.select(0,atoms))
}

pub(super) fn compare(reference:&SourceV7Scorer,path:&std::path::Path,migrated:&NativePolicy,
    inputs:&[&NativeDecision],device:&Device)->Result<serde_json::Value,Box<dyn std::error::Error>> {
    if inputs.is_empty() {return Err("packed comparison needs a nonempty learner batch".into());}
    for input in inputs {
        let mut changed=false;
        if !reference.check_decision(input,&mut changed) || changed {
            return Err("packed comparison accepts unchanged pre-0.113 observations only".into());
        }
    }
    let (source,_,flags,relations)=init_source_v7_shapes(
        manifest::pre_0113_v7_manifest(),migrated.hidden,migrated.is_joint(),device)?;
    let mut source=source.try_load_record(burn::store::ModuleRecord::load(path)?)?;
    let source_table=descriptor_table(&source,&reference.bag_rows,device);
    let flag_columns=flags.iter().map(|name|Flag::ALL.iter().position(|f|format!("{f:?}")==*name)
        .ok_or_else(||format!("source flag {name} is missing"))).collect::<Result<Vec<_>,_>>()?;
    // Packed storage keeps its current CSR width, but source relation IDs remain the
    // original forward/reverse ordinals. Unused tail rows only pad the fused list stride.
    let extra=2*(Relation::COUNT-relations.len());
    let pad_types=|block:&mut relations::ChildAggregation| {
        let old=block.types.weight.val();
        block.types.weight=block.types.weight.clone().map(|_|Tensor::cat(vec![
            old,Tensor::<2>::zeros([extra,migrated.hidden],device)],0));
    };
    let pad_links=|block:&mut relations::LinkAggregation| {
        let old=block.types.weight.val();
        block.types.weight=block.types.weight.clone().map(|_|Tensor::cat(vec![
            old,Tensor::<2>::zeros([extra,migrated.hidden],device)],0));
        let old=block.gates.val();
        block.gates=block.gates.clone().map(|_|Tensor::cat(vec![old,Tensor::<1>::zeros([extra],device)],0));
    };
    pad_types(&mut source.v2.as_mut().unwrap().children);
    let desc=source.descriptors.as_mut().unwrap();
    pad_links(&mut desc.links);pad_types(&mut desc.children2);pad_links(&mut desc.links2);
    let mut old_host=NativeHostBatch::pack(inputs);
    old_host.remap_source(&reference.row_lookup,relations.len());
    let mut old_batch=old_host.upload(device);
    old_batch.set_source_layout(Arc::new(SourcePackedLayout {table:source_table,flag_columns}));
    let new_batch=NativeHostBatch::pack_with_layout(inputs,old_batch.r,old_batch.k).upload(device);
    let migrated=migrated.clone().to_device(device);
    let (old_logits,old)=source.logits_and_output_packed(&old_batch);
    let (new_logits,new)=migrated.logits_and_output_packed(&new_batch);
    let a=old_logits.into_data().try_to_vec::<f32>()?;
    let b=new_logits.into_data().try_to_vec::<f32>()?;
    let alp=old.logp.into_data().try_to_vec::<f32>()?;
    let blp=new.logp.into_data().try_to_vec::<f32>()?;
    let av=old.value.into_data().try_to_vec::<f32>()?;
    let bv=new.value.into_data().try_to_vec::<f32>()?;
    let (mut raw,mut logp,mut value,mut raw_scaled,mut value_scaled,mut kl,mut ratio)=(0f64,0f64,0f64,0f64,0f64,0f64,0f64);
    let mut candidates=0usize;
    for (lane,input) in inputs.iter().enumerate() {
        let mut divergence=0.;
        for position in 0..input.slots.len() {
            let i=lane*old_batch.k+position;
            if [a[i],b[i],alp[i],blp[i]].iter().any(|v|!v.is_finite()) {
                return Err("non-finite same-backend packed policy output".into());
            }
            let d=(f64::from(a[i])-f64::from(b[i])).abs();
            let dl=f64::from(blp[i])-f64::from(alp[i]);
            raw=raw.max(d);logp=logp.max(dl.abs());
            raw_scaled=raw_scaled.max(d/(2e-4+2e-6*f64::from(a[i]).abs()));
            ratio=ratio.max(dl.exp_m1().abs());
            divergence+=f64::from(alp[i]).exp()*(-dl);
            candidates+=1;
        }
        if !av[lane].is_finite() || !bv[lane].is_finite() {return Err("non-finite packed critic".into());}
        let d=(f64::from(av[lane])-f64::from(bv[lane])).abs();
        value=value.max(d);value_scaled=value_scaled.max(d/(2e-5+2e-6*f64::from(av[lane]).abs()));
        kl=kl.max(divergence.abs());
    }
    // Recorded behavior logp cancels in r_new/r_source = exp(new_lp-source_lp).
    // Bound relative ratio perturbation to 0.2%, 100x below the production
    // trainer's 20% clipping interval; policy KL is independently bounded.
    let pass=raw_scaled<=1. && value_scaled<=1. && ratio<=0.002 && kl<=1e-6;
    let report=serde_json::json!({"pass":pass,"backend":if relations::cube(device) {"cuda_packed"}else{"cpu_packed"},
        "batch":inputs.len(),"rows":old_batch.r,"candidate_capacity":old_batch.k,"candidates":candidates,
        "max_abs_logit":raw,"max_abs_logp":logp,"max_abs_value":value,
        "max_scaled_logit":raw_scaled,"max_scaled_value":value_scaled,"max_ppo_ratio_change":ratio,"max_abs_kl":kl,
        "bounds":{"logit_atol":2e-4,"value_atol":2e-5,"rtol":2e-6,"ppo_ratio_change":0.002,"abs_kl":1e-6}});
    if !pass {return Err(format!("same-backend packed transfer failed: {report}").into());}
    Ok(report)
}
