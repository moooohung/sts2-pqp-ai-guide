//! The checkpoint's trainer distribution, sampled in the trainer's BTreeMap order.
use super::*;
use std::collections::BTreeMap;
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct TrainingMix {
 pub character_weights:BTreeMap<String,f64>,pub party_weights:Vec<f64>,
 #[serde(default="default_ascension")]
 pub ascension_min:u8,
 #[serde(default="a10_weights")]
 pub ascension_weights:Vec<f64>,
}
fn a10_weights()->Vec<f64>{vec![1.]}
impl TrainingMix{
 pub fn validate(&self)->Result<(),String>{
  if self.ascension_min!=10 || self.ascension_weights.len()!=1
   || !self.ascension_weights[0].is_finite() || self.ascension_weights[0]<=0. {
   return Err("AI-play training_mix requires ascension 10 only".into())
  }
  let registry=Namespace::Character.registry().ok_or("character registry")?;
  let current_roster=self.character_weights.len()==registry.count
   && registry.names.iter().all(|name|self.character_weights.contains_key(*name));
  // Observation vocabulary growth must not rebalance the user's existing v7 curriculum.
  let v7=sts2_policy::native::pre_0113_v7_manifest();
  let source_roster=v7["registries"].as_array().ok_or("v7 registries")?.iter()
   .find(|r|r["name"]=="Character").ok_or("v7 character registry")?["ids"].as_array().ok_or("v7 character ids")?;
  let v7_roster=self.character_weights.len()==source_roster.len()
   && source_roster.iter().all(|id|id["name"].as_str().is_some_and(|n|self.character_weights.contains_key(n)));
  if !(current_roster || v7_roster)
   || self.character_weights.values().any(|w|!w.is_finite()||*w<=0.)
   || self.party_weights.len()!=MAX_SEATS || self.party_weights.iter().any(|w|!w.is_finite()||*w<0.)
   || !self.party_weights.iter().sum::<f64>().is_finite() || self.party_weights.iter().sum::<f64>()<=0.
   || !self.character_weights.values().sum::<f64>().is_finite(){return Err("invalid trainer sampling distribution".into())}
  Ok(())
 }
 pub fn party(&self,seed:u64)->Vec<String>{
  let mut rng=Rng(seed);
  sts2_native_obs::sampling::party(&self.character_weights,&self.party_weights,||rng.uniform())
   .into_iter().map(|name|name.to_ascii_uppercase()).collect()
 }
}
#[cfg(test)]
mod tests {
 use super::*;
 #[test]
 fn the_frozen_v7_roster_of_a_migrated_checkpoint_validates_and_a_partial_roster_does_not(){
  let mix=|names:&[&str]|TrainingMix{character_weights:names.iter().map(|n|((*n).to_owned(),1.)).collect(),
   party_weights:vec![1.,0.,0.,0.],ascension_min:10,ascension_weights:vec![1.]};
  let v7=["Defect","Ironclad","Necrobinder","Regent","Silent"];
  assert!(mix(&v7).validate().is_ok());
  assert!(mix(&v7[..4]).validate().is_err());
 }
}
pub fn characters()->Vec<Value>{
 Namespace::Character.registry().unwrap().names.iter().map(|name|{
  let id=name.to_ascii_uppercase();
  let ko=match id.as_str(){"IRONCLAD"=>"아이언클래드","SILENT"=>"사일런트","DEFECT"=>"디펙트",
   "REGENT"=>"리젠트","NECROBINDER"=>"네크로바인더",_=>*name};
  json!({"id":id,"nameKo":ko})
 }).collect()
}
