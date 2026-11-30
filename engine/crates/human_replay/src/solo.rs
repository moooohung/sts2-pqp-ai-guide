//! Solo original-input replay. GoldReward auto-collection and suspended
//! selectors are folded at settled boundaries, never repaired with recorded RNGs.
use serde_json::{Value,json};
use sts2_native_obs::*;
use sts2_native_obs::reward::{Reward,State,Outcome,solo_objective_complete};
use sts2_sim::run::{RunManager,RunOptions,RunPhase,NativeRewardContent};
use crate::{checkpoint,recording::Recording,party::{Failure,ReplayStep,RolloutSample,fail,index,require_training_ascension}};
type Result<T>=std::result::Result<T,Failure>;

pub(crate) fn fresh(r:&Recording)->Result<RunManager>{
    if !r.is_v2()||r.party.len()!=1{return Err(fail("SOLO_V2_REQUIRED"));}
    Ok(RunManager::from_numeric_seed(r.numeric_seed.unwrap(),RunOptions{
        ascension:r.payload["ascension"].as_i64().ok_or_else(||fail("INVALID_ASCENSION"))?
            .try_into().map_err(|_|fail("INVALID_ASCENSION"))?,
        number_of_runs:sts2_sim::run::mp::MpUnlockState::all().number_of_runs,
        ..RunOptions::default()
    },r.party[0]))
}
pub struct VerifiedSolo<'a>{recording:&'a Recording,steps:Vec<ReplayStep>,boundaries:usize,floors:usize}
impl VerifiedSolo<'_>{
    pub fn steps(&self)->&[ReplayStep]{&self.steps}
    pub fn checked_boundaries(&self)->usize{self.boundaries}
    pub fn checked_floors(&self)->usize{self.floors}
    /// `reward` is the trainer's own contract (training_config.reward); each
    /// transition is measured across the native step, as native_run does.
    pub fn rollout(&self,reward:&Reward,mut emit:impl FnMut(RolloutSample<'_>))->Result<()>{
        reward.validate().map_err(|_|fail("INVALID_REWARD_CONFIG"))?;
        let mut rewards=Vec::with_capacity(self.steps.len());
        {
            let mut game=fresh(self.recording)?;
            let mut encoder=NativeEncoder::new();let mut obs=Box::new(NativeObsV1::new());
            let mut decision=DecisionId{episode:self.recording.numeric_seed.unwrap(),generation:0,actor:0};
            for s in &self.steps{
                encoder.encode_solo(&game,decision,&mut obs).map_err(|_|fail("VERIFIED_PLAN_REPLAY_FAILED"))?;
                let before=State::solo(&game);
                encoder.dispatch_solo(&mut game,&mut decision,&mut obs,s.candidate_slot)
                    .map_err(|_|fail("VERIFIED_PLAN_REPLAY_FAILED"))?;
                let outcome=s.terminal.then(||if solo_objective_complete(&game){Outcome::Won}else{Outcome::Death});
                let t=reward.transition_outcome(&before,&State::solo(&game),outcome);
                if !t.team_reward.is_finite(){return Err(fail("INVALID_REWARD_CONFIG"));}
                rewards.push(t.team_reward);
            }
        }
        let mut game=fresh(self.recording)?;
        let mut encoder=NativeEncoder::new();let mut obs=Box::new(NativeObsV1::new());
        let mut decision=DecisionId{episode:self.recording.numeric_seed.unwrap(),generation:0,actor:0};
        for (s,&reward) in self.steps.iter().zip(&rewards){
            encoder.encode_solo(&game,decision,&mut obs).map_err(|_|fail("VERIFIED_PLAN_REPLAY_FAILED"))?;
            let view=obs.view().map_err(|_|fail("NATIVE_OBSERVATION_FAILED"))?;
            let mask:Vec<_>=(0..view.candidate_len).map(|i|view.candidates.sampleable(i,view.candidate_len)).collect();
            if !mask[s.candidate_slot]||obs.binding(s.candidate_slot,decision,1)
                .map_err(|_|fail("VERIFIED_PLAN_REPLAY_FAILED"))?.command!=s.command {
                return Err(fail("VERIFIED_PLAN_REPLAY_FAILED"));
            }
            emit(RolloutSample{observation:view,position:mask[..s.candidate_slot].iter().filter(|b|**b).count(),
                legal_mask:mask,chosen_action_index:s.candidate_slot,reward,terminal:s.terminal,seat:0});
            encoder.dispatch_solo(&mut game,&mut decision,&mut obs,s.candidate_slot)
                .map_err(|_|fail("VERIFIED_PLAN_REPLAY_FAILED"))?;
        }Ok(())
    }
}
struct Replay<'a>{
    live:bool,
    // Boxed, as in party::Replay: the encoder is large, and each by-value move of a replay
    // would otherwise copy it through the advisor's stack.
    recording:&'a Recording,game:RunManager,encoder:Box<NativeEncoder>,obs:Box<NativeObsV1>,decision:DecisionId,
    history:Vec<Value>,group:usize,backings:Vec<Option<usize>>,done:Vec<bool>,finished:Vec<bool>,
    steps:Vec<ReplayStep>,boundaries:usize,floors:usize,seq:usize,inputs_done:bool,
}
impl<'a> Replay<'a>{
    fn check_before(&mut self)->Result<()>{
        let row=&self.recording.payload["actions"][self.seq];
        checkpoint::compare(&checkpoint::project(&self.game.checkpoint_view(),&self.history,0)?,
            &row["before"])?;
        self.boundaries+=1;Ok(())
    }
    fn matches_before(&self,game:&RunManager)->Result<bool>{
        Ok(checkpoint::compare(&checkpoint::project(&game.checkpoint_view(),&self.history,0)?,
            &self.recording.payload["actions"][self.seq]["before"]).is_ok())
    }
    /// Recordings made before the recorder wrote NTreasureRoom's chest button as its own
    /// `OpenChest` row (OnChestButtonReleased -> OpenChest, NTreasureRoom.cs:203-227) carry
    /// no input for it. The open goes before the first row whose `before` shows the chest's
    /// Rewards RNG draw and gold (OneOffSynchronizer.cs:111-124). A chest that draws nothing
    /// (Hook.ShouldGenerateTreasure false) leaves no trace, so once other rows precede the
    /// relic choice or the map its place is unknown and the replay refuses.
    fn place_unrecorded_chest_open(&mut self)->Result<()>{
        if self.game.phase()!=RunPhase::Treasure||!self.game.native_treasure_chest_closed(){return Ok(());}
        let rows=self.recording.payload["actions"].as_array().unwrap();
        let kind=rows[self.seq]["action"]["kind"].as_str().unwrap_or_default();
        if kind=="OpenChest"{return Ok(());}
        // The relic button, the Skip and the map all need the opened chest.
        let needs_open=matches!(kind,"Collect"|"SkipRelic"|"Move");
        let at_entry=self.seq.checked_sub(1).is_some_and(|i|rows[i]["action"]["kind"]=="Move");
        let closed=self.matches_before(&self.game)?;
        let mut opened=self.game.clone();
        open_chest(&mut opened,self.decision)?;
        match (closed,self.matches_before(&opened)?) {
            (false,true)=>self.dispatch_offer(SoloCommand::OpenTreasure,None),
            // Only the live advisor's decision is published before the chest opens
            // (AdvisorDecisions.cs:137-139): its choice is the chest button, then the choice.
            (true,false) if needs_open&&!self.live=>Err(fail("TREASURE_CHEST_NOT_OPENED")),
            (true,true) if needs_open&&!at_entry=>Err(fail("TREASURE_CHEST_OPEN_AMBIGUOUS")),
            _=>Ok(()),
        }
    }
    fn new(r:&'a Recording)->Result<Self>{
        let game=fresh(r)?;
        crate::certification::initialization(r,&game.initialization_checkpoint_view()
            .map_err(|_|fail("INITIALIZATION_VIEW_UNAVAILABLE"))?)?;
        let n=r.payload["actions"].as_array().unwrap().len();
        Ok(Self{live:false,recording:r,game,encoder:Box::new(NativeEncoder::new()),obs:Box::new(NativeObsV1::new()),
            decision:DecisionId{episode:r.numeric_seed.unwrap(),generation:0,actor:0},history:Vec::new(),
            group:0,backings:Vec::new(),done:vec![false;n],finished:vec![false;n],
            steps:Vec::new(),boundaries:0,floors:0,seq:0,inputs_done:false})
    }
    fn legal(&mut self)->Result<Vec<(usize,Binding)>>{
        self.encoder.encode_solo(&self.game,self.decision,&mut self.obs).map_err(|_|fail("NATIVE_OBSERVATION_FAILED"))?;
        let v=self.obs.view().map_err(|_|fail("NATIVE_OBSERVATION_FAILED"))?;
        if v.status!=DecisionStatus::Actionable{return Err(fail("ORIGINAL_INPUT_HAS_NO_NATIVE_DECISION"));}
        (0..v.candidate_len).filter(|&i|v.candidates.sampleable(i,v.candidate_len))
            .map(|i|self.obs.binding(i,self.decision,1).map(|b|(i,b))
                .map_err(|_|fail("NATIVE_BINDING_FAILED"))).collect()
    }
    fn execute(&mut self,c:SoloCommand)->Result<()>{
        self.execute_offer(c,None)
    }
    /// The treasure room's Proceed once the relic picking has finished (NTreasureRoom.cs:
    /// 249-255), before a recorded map move; the recorder writes no row for it. A chest
    /// still closed here was placed by `place_unrecorded_chest_open`.
    fn leave_treasure(&mut self)->Result<()>{
        if self.game.native_treasure_chest_closed(){self.dispatch_offer(SoloCommand::OpenTreasure,None)?;}
        if self.game.native_treasure_picking_finished(){self.execute(SoloCommand::SkipRewards)?;}
        Ok(())
    }
    /// The relic button or the Skip. On a still closed chest (the advisor's room-entry
    /// decision, whose `before` was checked against the closed chest) the native sequence is
    /// the chest button, then the choice (NTreasureRoom.cs:203-245).
    fn treasure_choice(&mut self,c:SoloCommand)->Result<()>{
        if self.game.native_treasure_chest_closed(){
            self.dispatch_offer(SoloCommand::OpenTreasure,None)?;
            self.dispatch_offer(c,None)
        }else{self.execute(c)}
    }
    fn execute_offer(&mut self,c:SoloCommand,offer:Option<u64>)->Result<()>{
        // Multi-card selection prefixes only update selector bookkeeping.
        // Every emitted native decision must still match an original boundary.
        self.check_before()?;
        self.dispatch_offer(c,offer)
    }
    fn dispatch_offer(&mut self,c:SoloCommand,offer:Option<u64>)->Result<()>{
        let command=Command::Solo(c);
        let slots:Vec<_>=self.legal()?.into_iter().filter(|(_,b)|b.command==command&&
            offer.is_none_or(|o|b.offer_instance==Some(o))).collect();
        if slots.len()!=1{return Err(fail("ORIGINAL_INPUT_HAS_NO_EXACT_NATIVE_ACTION"));}
        let slot=slots[0].0;
        self.encoder.dispatch_solo(&mut self.game,&mut self.decision,&mut self.obs,slot)
            .map_err(|_|fail("NATIVE_ACTION_REJECTED"))?;
        self.steps.push(ReplayStep{actor:0,command,candidate_slot:slot,source_seq:self.seq,forced:false,
            floor:self.game.run_ctx().total_floor.max(0) as u32,terminal:self.game.phase()==RunPhase::RunOver});
        Ok(())
    }
    fn prepare(&mut self,expected:&Value)->Result<()>{
        let all=expected.as_array().ok_or_else(||fail("MISSING_REWARD_CHECKPOINT"))?;
        if all.len()<self.history.len(){return Err(fail("REWARD_HISTORY_SHRANK"));}
        if all.len()==self.history.len(){return Ok(());}
        let mut offers=Vec::new();let mut backings=Vec::new();
        if self.game.phase()==RunPhase::Treasure{
            return Err(fail("TREASURE_REWARD_LEDGER_UNSUPPORTED"));
        }else{
            backings.extend(self.game.native_reward_indices().map(Some));
            for i in ledger(&backings,self.room_end_rewards()){
                offers.push(reward_offer(&self.game.native_reward(i).unwrap().content)?);
            }
        }
        checkpoint::compare(&Value::Array(offers.clone()),&Value::Array(all[self.history.len()..].to_vec()))?;
        self.group=self.history.len();self.history.extend(offers);self.backings=backings;Ok(())
    }
    fn display(&self,original:usize)->Result<u32>{
        let backing=self.backings.get(original).copied().flatten().ok_or_else(||fail("INVALID_REWARD_INDEX"))?;
        self.game.native_reward_indices().position(|i|i==backing).map(|i|i as u32)
            .ok_or_else(||fail("REWARD_ALREADY_CONSUMED"))
    }
    fn history_index(&self,original:usize)->Result<usize>{
        let backing=self.backings.get(original).copied().flatten().ok_or_else(||fail("INVALID_REWARD_INDEX"))?;
        Ok(self.group+ledger(&self.backings,self.room_end_rewards()).iter().position(|&i|i==backing)
            .ok_or_else(||fail("INVALID_REWARD_INDEX"))?)
    }
    fn room_end_rewards(&self)->bool{
        use sts2_sim::tables::RoomType;
        matches!(self.game.run_ctx().room_type,RoomType::Monster|RoomType::Elite|RoomType::Boss)
    }
    fn state(&self)->Result<Value>{Ok(checkpoint::project_state(&self.game.checkpoint_view(),&self.history,0)?)}
    fn floor(&mut self)->Result<()>{
        if self.live {return Ok(());}
        let all=self.recording.payload["floor_digests"].as_array().unwrap();
        let floor=self.game.run_ctx().total_floor;
        if self.floors>0&&all[self.floors-1]["floor"].as_i64()==Some(floor as i64){return Ok(());}
        let row=all.get(self.floors).ok_or_else(||fail("MISSING_FLOOR_CERTIFICATE"))?;
        if row["floor"].as_i64()!=Some(floor as i64)||
            row["act"].as_i64()!=Some(self.game.run_ctx().act_index as i64+1)||
            row["after_action"].as_i64()!=Some(self.seq as i64-1){
            return Err(fail("FLOOR_CERTIFICATE_ORDER_MISMATCH"));
        }
        self.prepare(&row["state"]["replay"]["rewards"])?;
        checkpoint::compare(&self.state()?,&row["state"])?;self.floors+=1;Ok(())
    }
    fn finish(&mut self,mut seq:usize)->Result<()>{
        self.done[seq]=true;
        loop{
            let rows=self.recording.payload["actions"].as_array().unwrap();
            if rows.iter().enumerate().any(|(i,r)|r["parent_seq"].as_u64()==Some(seq as u64)&&!self.finished[i]){break;}
            let row=&rows[seq];
            if !self.live&&row["parent_seq"].is_null()&&row["action"]["kind"]!="EndTurn"&&
                !(self.game.checkpoint_view().combat.is_some_and(|c|c.is_over)&&row["action"]["kind"]=="PlayCard")&&
                !(row["action"]["kind"]=="Collect"&&row["action"]["reward_type"]=="relic"){
                self.prepare(&row["after"]["replay"]["rewards"])?;
                checkpoint::compare(&self.state()?,&row["after"])?;self.boundaries+=1;self.floor()?;
            }
            self.finished[seq]=true;
            let Some(parent)=row["parent_seq"].as_u64() else{break};
            seq=parent as usize;if !self.done[seq]{break;}
        }Ok(())
    }
    fn drive(&mut self)->Result<()>{
        for seq in 0..self.done.len(){
            if self.live && self.done[seq] {continue;}
            self.seq=seq;let row=&self.recording.payload["actions"][seq];let a=&row["action"];
            self.prepare(&row["before"]["rewards"])?;
            if a["kind"]=="Move" && self.game.native_awaiting_next_act() {
                self.dispatch_offer(SoloCommand::Skip,None)?;
            }
            self.place_unrecorded_chest_open()?;
            // An original selector with no more candidates than MinSelect returns them without a
            // picker (CardSelectCmd.cs:157-160,520-523: ArrowStab with zero or one Shoot in
            // discard), yet the recorder logs a Choose child snapshotted mid-play. The native
            // selector resolves the same way; the row is part of its parent action: no input,
            // no boundary. The parent's after-checkpoint certifies the result.
            let absorbed=a["kind"]=="Choose"&&a["indices"].is_array()&&
                !row["parent_seq"].is_null()&&self.game.native_choice().is_none()&&
                (self.game.phase()!=RunPhase::Combat||
                    self.game.combat().is_none_or(|c|c.pending_choice_for_player(0).is_none()));
            if !absorbed {self.check_before()?;}
            self.floor()?;
            match a["kind"].as_str().unwrap(){
                "Choose" if absorbed=>{}
                "EventChoice"=>{
                    let v=self.game.checkpoint_view();
                    let option=v.event.as_ref().and_then(|e|e.options.get(index(&a["index"]).ok()? as usize))
                        .ok_or_else(||fail("INVALID_EVENT_OPTION"))?.identity.id;
                    if checkpoint::project(&v,&self.history,0)?["event_options"][index(&a["index"])? as usize]["id"]!=a["option_id"]{
                        return Err(fail("EVENT_OPTION_IDENTITY_MISMATCH"));
                    }
                    self.execute_offer(SoloCommand::EventChoice{option},Some(index(&a["index"])? as u64))?;
                }
                "PickCardBundle"=>{
                    let i=index(&a["index"])? as usize;
                    let mut matched=false;
                    for j in self.game.native_reward_indices(){
                        if let NativeRewardContent::Bundles(b)=self.game.native_reward(j).unwrap().content{
                            let cards=b.get(i).ok_or_else(||fail("INVALID_BUNDLE_INDEX"))?;
                            checkpoint::compare(&json!(cards.iter().map(checkpoint::card)
                                .collect::<std::result::Result<Vec<_>,_>>()?),&a["cards"])?;matched=true;
                        }
                    }
                    if !matched{return Err(fail("MISSING_NATIVE_BUNDLE"));}
                    self.execute(SoloCommand::PickCardBundle{index:i as u32})?;
                }
                "BuyCard"=>self.execute(SoloCommand::BuyCard{index:index(&a["index"])?})?,
                "BuyRelic"=>self.execute(SoloCommand::BuyRelic{index:index(&a["index"])?})?,
                "BuyPotion"=>self.execute(SoloCommand::BuyPotion{index:index(&a["index"])?})?,
                "RemoveCard"=>self.execute(SoloCommand::RemoveCard)?,
                "RestOption"=>self.execute(SoloCommand::RestOption{index:index(&a["index"])?})?,
                "PickRelicReward"=>{
                    let n=index(&a["reward_index"])? as usize;
                    let history=self.history_index(n)?;
                    if self.history[history]["model"]!=a["relic_id"] {return Err(fail("RELIC_IDENTITY_MISMATCH"));}
                    let backing=self.backings[n].ok_or_else(||fail("INVALID_REWARD_INDEX"))?;
                    let active=self.game.native_reward(backing).ok_or_else(||fail("INVALID_REWARD_INDEX"))?.active;
                    self.execute(SoloCommand::PickRelicReward{reward_index:if active {None}else{Some(self.display(n)?)}})?;
                    self.history[history]["selected"]=true.into();
                }
                "Move"=>{self.leave_treasure()?;
                    if self.game.phase()==RunPhase::Shop {self.dispatch_offer(SoloCommand::LeaveShop,None)?;}
                    self.execute(SoloCommand::Move{
                    x:i32::try_from(a["coord"][0].as_i64().ok_or_else(||fail("INVALID_MAP_COORD"))?)
                        .map_err(|_|fail("INVALID_MAP_COORD"))?,
                    y:i32::try_from(a["coord"][1].as_i64().ok_or_else(||fail("INVALID_MAP_COORD"))?)
                        .map_err(|_|fail("INVALID_MAP_COORD"))?})?}
                "PlayCard"=>{
                    let hand=index(&a["hand_index"])?;
                    let v=self.game.checkpoint_view();let c=v.combat.ok_or_else(||fail("MISSING_NATIVE_COMBAT"))?;
                    let k=*c.players[0].hand.get(hand as usize).ok_or_else(||fail("INVALID_HAND_INDEX"))?;
                    checkpoint::compare(&checkpoint::card(&c.cards[k as usize])?,&a["card"])?;
                    let target=if a["target"].is_null(){None}else{
                        Some(u16::try_from(index(&a["target"]["index"])?).map_err(|_|fail("INVALID_TARGET_INDEX"))?)
                    };
                    self.execute(SoloCommand::PlayCard{hand,target})?;
                }
                "EndTurn"=>self.execute(SoloCommand::EndTurn)?,
                "Skip" if self.live=>self.execute(SoloCommand::Skip)?,
                "SkipRewards" if self.live=>self.execute(SoloCommand::SkipRewards)?,
                "SkipPotion" if self.live=>self.execute(SoloCommand::SkipPotion)?,
                // The treasure room's Skip is its proceed button in skip mode (NTreasureRoom.cs:176-185).
                "SkipRelic" if self.game.phase()==RunPhase::Treasure=>self.treasure_choice(SoloCommand::SkipTreasureRelic)?,
                "SkipRelic" if self.live=>self.execute(SoloCommand::SkipRelic)?,
                "OpenChest"=>{
                    if self.game.phase()!=RunPhase::Treasure||!self.game.native_treasure_chest_closed(){
                        return Err(fail("TREASURE_CHEST_NOT_CLOSED"));
                    }
                    self.execute(SoloCommand::OpenTreasure)?;
                }
                "DiscardPotion"=>{
                    let slot=index(&a["slot_index"])?;
                    let p=self.game.run_ctx().potions.get(slot as usize).copied().flatten().ok_or_else(||fail("MISSING_POTION"))?;
                    if json!(checkpoint::potion_name(p))!=a["potion_id"]{return Err(fail("POTION_IDENTITY_MISMATCH"));}
                    self.execute(SoloCommand::DiscardPotion{slot})?;
                }
                "OpenReward"=>{
                    let n=index(&a["reward_index"])? as usize;let display=self.display(n)?;
                    let backing=self.backings[n].unwrap();
                    if !self.game.native_reward(backing).unwrap().active {
                        self.execute(SoloCommand::OpenReward{reward_index:display})?;
                    }
                }
                "PickCard"=>{
                    if a["reward_type"]!="card"{return Err(fail("CARD_REWARD_KIND_MISMATCH"));}
                    let r=self.history_index(index(&a["reward_index"])? as usize)?;
                    let reward=self.history.get(r).ok_or_else(||fail("INVALID_REWARD_INDEX"))?;
                    checkpoint::compare(&reward["cards"],&a["offered_cards"])?;
                    let i=index(&a["index"])?;
                    self.execute(SoloCommand::PickCard{index:i})?;
                    self.history[r]["cards"].as_array_mut().unwrap().remove(i as usize);
                    self.history[r]["selected"]=true.into();
                }
                "Collect" if self.game.phase()==RunPhase::Treasure=>{
                    let id=self.game.native_treasure_relic().ok_or_else(||fail("MISSING_TREASURE_OFFER"))?;
                    if json!(id.name())!=a["relic_id"]||a["reward_index"]!=0{
                        return Err(fail("TREASURE_IDENTITY_MISMATCH"));
                    }
                    self.treasure_choice(SoloCommand::Collect)?;
                }
                "Collect" if a["reward_type"]=="gold"=>{
                    let n=index(&a["reward_index"])? as usize;
                    let r=self.history_index(n)?;
                    if self.history.get(r).is_none_or(|o|o["kind"]!="GoldReward"||o["selected"]!=false){
                        return Err(fail("INVALID_GOLD_COLLECTION"));
                    }
                    // GoldReward.OnSelect: PlayerCmd.GainGold when this button is claimed.
                    self.execute(SoloCommand::CollectGold{reward_index:self.display(n)?})?;
                    self.history[r]["selected"]=true.into();
                }
                // Pael's Wing's SACRIFICE (PaelsWing.cs:73-81) is EndSelectionAndCompleteReward:
                // the open CardReward completes with its cards still on it (CardReward.OnSelect).
                "SacrificeCardReward"=>{
                    if a["reward_type"]!="card"{return Err(fail("CARD_REWARD_KIND_MISMATCH"));}
                    let r=self.history_index(index(&a["reward_index"])? as usize)?;
                    if self.history.get(r).is_none_or(|o|o["kind"]!="CardReward"||o["selected"]!=false){
                        return Err(fail("INVALID_REWARD_INDEX"));
                    }
                    self.execute(SoloCommand::SacrificeCardReward)?;
                    self.history[r]["selected"]=true.into();
                }
                "PickSpecialCard"=>{
                    // The recorder writes the special card's only index 0; the live option omits it.
                    if a["reward_type"]!="special_card"||!(a["index"].is_null()||a["index"]==0){
                        return Err(fail("CARD_REWARD_KIND_MISMATCH"));
                    }
                    let n=index(&a["reward_index"])? as usize;
                    let r=self.history_index(n)?;
                    if self.history.get(r).is_none_or(|o|o["kind"]!="SpecialCardReward"||o["selected"]!=false||
                        o["cards"]!=json!([a["card"]])){
                        return Err(fail("SPECIAL_CARD_IDENTITY_MISMATCH"));
                    }
                    // SpecialCardReward.OnSelect keeps its card on the button; only IsSelected flips.
                    self.execute(SoloCommand::PickSpecialCard{reward_index:self.display(n)?})?;
                    self.history[r]["selected"]=true.into();
                }
                "PickPotion"=>{
                    let n=index(&a["reward_index"])? as usize;
                    let backing=self.backings.get(n).copied().flatten().ok_or_else(||fail("INVALID_REWARD_INDEX"))?;
                    let reward=self.game.native_reward(backing).ok_or_else(||fail("MISSING_POTION_REWARD"))?;
                    let history=self.history_index(n)?;
                    if self.history[history]["model"]!=a["potion_id"]{return Err(fail("POTION_IDENTITY_MISMATCH"));}
                    self.execute(SoloCommand::PickPotion{reward_index:if reward.active{None}else{Some(self.display(n)?)}})?;
                    self.history[history]["selected"]=true.into();
                }
                "UsePotion"=>{
                    let slot=index(&a["slot_index"])?;
                    let p=self.game.run_ctx().potions.get(slot as usize).copied().flatten().ok_or_else(||fail("MISSING_POTION"))?;
                    if json!(checkpoint::potion_name(p))!=a["potion_id"]{return Err(fail("POTION_IDENTITY_MISMATCH"));}
                    // The recorder omits the target of untargeted potions (TargetType AllEnemies,
                    // e.g. ExplosiveAmpoule) and names the owner for Self potions.
                    let t=&a["target"];
                    let at=|i:u64|t["index"].as_u64()==Some(i);
                    let wanted=|r:PotionRecipient|match (t["side"].as_str(),r) {
                        (None,PotionRecipient::None)=>t.is_null(),
                        (Some("player"),PotionRecipient::None)=>at(0),
                        (Some("player"),PotionRecipient::Player(i))=>at(i.into()),
                        (Some("enemy"),PotionRecipient::Creature(i))=>at(i.into()),
                        _=>false,
                    };
                    let commands:Vec<_>=self.legal()?.into_iter().filter_map(|(_,b)|match b.command {
                        Command::Solo(c@SoloCommand::UsePotion{slot:s,target}) if s==slot&&wanted(target)=>Some(c),
                        _=>None}).collect();
                    if commands.len()!=1 {return Err(fail("POTION_TARGET_UNSUPPORTED"));}
                    self.execute(commands[0])?;
                }
                "Choose"=>{
                    let indices=a["indices"].as_array().ok_or_else(||fail("MISSING_SELECTOR_INDICES"))?;
                    for (i,n) in indices.iter().enumerate(){
                        let mut n=index(n)?;
                        if let Some(choice)=self.game.native_choice(){
                            let card=choice.card(n as usize).ok_or_else(||fail("INVALID_SELECTOR_INDEX"))?.card;
                            checkpoint::compare(&checkpoint::card(card)?,&a["cards"][i])?;
                        }else if let Some(c)=self.game.checkpoint_view().combat
                            && let Some(choice)=c.pending_choice.as_ref().filter(|p|p.player==0){
                            n=combat_pile_option(c,choice.source,n as usize,&a["cards"][i])? as _;
                        }
                        self.execute(SoloCommand::Choose{index:n})?;
                    }
                    if self.game.native_choice().is_some_and(|c|c.can_confirm())||
                        (indices.is_empty()&&self.game.phase()==RunPhase::Combat){
                        // PowerPotion.cs:29 permits an empty ChooseACard
                        // result; native combat selectors expose that as
                        // ConfirmChoice, not the reward-menu Skip command.
                        self.execute(SoloCommand::ConfirmChoice)?;
                    }else if indices.is_empty(){self.execute(SoloCommand::Skip)?;}
                }
                _=>return Err(fail("ORIGINAL_INPUT_FOLD_UNSUPPORTED")),
            }
            self.finish(seq)?;
        }
        self.inputs_done=true;
        if self.live {return Ok(());}
        if self.finished.iter().any(|b|!*b)||self.floors!=self.recording.payload["floor_digests"].as_array().unwrap().len(){
            return Err(fail("UNCONSUMED_ORIGINAL_INPUT"));
        }
        if self.game.phase()!=RunPhase::RunOver||self.game.observation_full_run_victory()||
            self.recording.payload["result"]["won"]!=false{
            return Err(fail("NATIVE_TERMINAL_DIVERGENCE"));
        }
        checkpoint::compare(&self.state()?,&self.recording.payload["result"]["terminal_state"])?;
        self.boundaries+=1;Ok(())
    }
}
/// The recorder's ledger is the RewardsSet list as RewardsSet.Offer is entered (rewardIndices,
/// InventoryAdapters.cs IndexRewards). A room-end set is already generated and sorted by
/// RewardsSetIndex then (CombatRoom.cs:239 GenerateForRoomEnd, RewardsSet.cs:116), so it is
/// display order: a Thieving Hopper's SpecialCardReward precedes the CardReward. A custom set
/// (RewardsCmd.OfferCustom: Neow, events) is offered unsorted, in creation order.
fn ledger(backings:&[Option<usize>],room_end:bool)->Vec<usize>{
    let mut ledger:Vec<usize>=backings.iter().copied().flatten().collect();
    if !room_end{ledger.sort_unstable();}
    ledger
}
fn reward_offer(content:&NativeRewardContent)->Result<Value>{
    Ok(match *content{
        NativeRewardContent::Gold(gold)=>json!({"kind":"GoldReward","selected":false,"cards":[],"gold":gold}),
        NativeRewardContent::Cards{cards,..}=>json!({"kind":"CardReward","selected":false,
            "cards":cards.iter().map(checkpoint::card).collect::<std::result::Result<Vec<_>,_>>()?}),
        NativeRewardContent::Potion(p)=>json!({"kind":"PotionReward","selected":false,"cards":[],
            "model":checkpoint::potion_name(p)}),
        NativeRewardContent::Relic(r)=>json!({"kind":"RelicReward","selected":false,"cards":[],"model":r.name()}),
        NativeRewardContent::SpecialCard{card,..}=>json!({"kind":"SpecialCardReward","selected":false,
            "cards":[checkpoint::card(card)?]}),
        _=>return Err(fail("UNSUPPORTED_REWARD_OFFER")),
    })
}
#[cfg(test)]
#[test]
fn reward_ledger_follows_room_end_display_order_and_custom_creation_order(){
    // Thieving Hopper room end: SpecialCard (backing 2) is displayed before the CardReward (backing 1).
    assert_eq!(ledger(&[Some(0),Some(2),Some(1)],true),vec![0,2,1]);
    assert_eq!(ledger(&[Some(0),Some(2),Some(1)],false),vec![0,1,2]);
    let card=sts2_sim::card::Card::from_factory(sts2_sim::tables::CardId::StrikeIronclad,false,4).unwrap();
    assert_eq!(reward_offer(&NativeRewardContent::SpecialCard{owner:0,card:&card}).unwrap(),
        json!({"kind":"SpecialCardReward","selected":false,"cards":[{"id":"STRIKE_IRONCLAD","upgrade":0}]}));
}
/// The recorder stores a FromCombatPile pick by its position in the filtered pile
/// (HumanPlayRecorder InventoryAdapters.BeforePile); a draw-pile selector lists its
/// options `orderby Rarity, card` (CardSelectCmd.FromCombatPile), as the native one does.
fn pile_option(options:&[u16],draw:&[u16],source:sts2_sim::combat::PileKind,n:usize)->Option<usize>{
    let mut by_pile:Vec<usize>=(0..options.len()).collect();
    if source==sts2_sim::combat::PileKind::Draw {
        by_pile.sort_by_key(|&i|draw.iter().position(|&k|k==options[i]));
    }
    by_pile.get(n).copied()
}
fn combat_pile_option(c:&sts2_sim::combat::Combat,source:sts2_sim::combat::PileKind,n:usize,expected:&Value)
    ->Result<usize>{
    let i=pile_option(&c.choice_options,&c.players[0].draw,source,n).ok_or_else(||fail("INVALID_SELECTOR_INDEX"))?;
    checkpoint::compare(&checkpoint::card(&c.cards[c.choice_options[i] as usize])?,expected)?;
    Ok(i)
}
#[cfg(test)]
#[test]
fn draw_pile_pick_uses_recorded_pile_position(){
    use sts2_sim::combat::PileKind;
    // Draw pile 7,3,9 shown sorted as 9,7,3: the recorded pile index 1 is card 3.
    assert_eq!(pile_option(&[9,7,3],&[7,3,9],PileKind::Draw,1),Some(2));
    assert_eq!(pile_option(&[9,7,3],&[7,3,9],PileKind::Discard,1),Some(1));
    assert_eq!(pile_option(&[9,7,3],&[7,3,9],PileKind::Draw,3),None);
}
/// Drives every original input; the replay (when one started) keeps the native steps
/// reproduced before the first divergence.
fn drive_all(recording:&Recording)->(Option<Replay<'_>>,Result<()>){
    if crate::recording::validate_parents(&recording.payload).is_err(){
        return (None,Err(fail("INVALID_PARENT_SEQUENCE")));
    }
    if let Err(e)=crate::state_hash::validate(recording){return (None,Err(e.into()));}
    let mut replay=match Replay::new(recording){Ok(replay)=>replay,Err(e)=>return (None,Err(e))};
    let result=replay.drive().map_err(|mut e|{if e.seq.is_none(){e.seq=Some(replay.seq);}e});
    (Some(replay),result)
}
#[cfg(test)]
mod original_a0_controls {
    #[test]
    #[ignore = "requires original DLL A0 payloads"]
    fn replay_controls() {
        let paths=std::env::var_os("HPR_A0_CONTROLS").unwrap();
        let mut failures=Vec::new();
        for path in std::env::split_paths(&paths) {
            let recording=crate::load_evidence(&std::fs::read(&path).unwrap()).unwrap();
            match super::drive_all(&recording).1 {
                Ok(())=>eprintln!("PASS {}",path.display()),
                Err(e)=>failures.push((path,e)),
            }
        }
        assert!(failures.is_empty(),"{failures:?}");
    }
}
pub fn verify(recording:&Recording)->Result<VerifiedSolo<'_>>{
    require_training_ascension(recording)?;
    verify_replay(recording)
}
fn verify_replay(recording:&Recording)->Result<VerifiedSolo<'_>>{
    let (replay,result)=drive_all(recording);
    result?;
    let replay=replay.expect("a fully driven recording has a replay");
    Ok(VerifiedSolo{recording,steps:replay.steps,boundaries:replay.boundaries,floors:replay.floors})
}

#[cfg(test)]
mod special_card_capture {
    use super::*;

    fn fixture() -> Recording {
        let path = std::env::var_os("HPR_SPECIAL_CAPTURE").expect("set HPR_SPECIAL_CAPTURE to the A0 seed 1 payload");
        let recording = crate::load_evidence(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(recording.payload["ascension"].as_u64(), Some(0));
        recording
    }

    #[test]
    #[ignore = "requires the original DLL Ironclad A0 seed 1 capture"]
    fn production_rejects_a0_special_card_capture() {
        let failure = crate::verify(&fixture()).err().expect("A0 must not enter training");
        assert_eq!(failure.code, "TRAINING_ASCENSION_REQUIRED");
    }

    #[test]
    #[ignore = "requires the original DLL Ironclad A0 seed 1 capture"]
    fn a0_special_card_capture_native_parity() {
        let recording = fixture();
        let verified = verify_replay(&recording).unwrap_or_else(|failure| {
            let row = failure.seq.and_then(|seq| recording.payload["actions"].get(seq));
            panic!("first native replay failure: {failure:?}; DLL action: {:?}", row.map(|r| &r["action"]));
        });
        let steps = verified.steps();
        let picks: Vec<_> = steps.iter().enumerate().filter(|(_, step)| {
            matches!(step.command, Command::Solo(SoloCommand::PickSpecialCard { .. }))
        }).collect();
        assert_eq!(picks.len(), 1);
        let (position, pick) = picks[0];
        assert_eq!(pick.source_seq, 239);
        assert_eq!(recording.payload["actions"][239]["action"]["card"]["id"], "JUGGLING");
        let reward_steps: Vec<_> = steps[..position].iter().filter(|step| {
            (235..239).contains(&step.source_seq)
        }).map(|step| step.source_seq).collect();
        for source in [235, 237, 238] {
            assert!(reward_steps.contains(&source), "missing prior reward action {source}");
        }
        assert!(reward_steps.windows(2).all(|pair| pair[0] <= pair[1]));
        assert!(steps[position + 1..].iter().all(|step| !(235..239).contains(&step.source_seq)));
        eprintln!("{} native steps, {} DLL boundaries, {} floors",
            steps.len(), verified.checked_boundaries(), verified.checked_floors());
    }
}
pub(crate) fn reproduce(recording:&Recording)->crate::Reproduction{
    let (replay,result)=drive_all(recording);
    let (steps,inputs_done)=replay.map_or((Vec::new(),false),|r|(r.steps,r.inputs_done));
    crate::Reproduction{steps,ops:Vec::new(),inputs_done,failure:result.err()}
}

/// A live replay between requests: everything but the recording it reads and its scratch.
#[derive(Clone)]
pub(crate) struct Live{game:RunManager,decision:DecisionId,history:Vec<Value>,group:usize,backings:Vec<Option<usize>>,
    done:Vec<bool>,finished:Vec<bool>,steps:Vec<ReplayStep>,boundaries:usize,floors:usize,seq:usize}
impl Live {
    pub(crate) fn game_mut(&mut self)->&mut RunManager {&mut self.game}
    /// The checkpoint a recorder writes for this state, with its reward ledger.
    #[cfg(test)]
    pub(crate) fn checkpoint(&self)->Value {checkpoint::project(&self.game.checkpoint_view(),&self.history,0).unwrap()}
    #[cfg(test)]
    pub(crate) fn rewards(&self)->&[Value] {&self.history}
}

/// The chest button on `game`, as the native decision offers it.
fn open_chest(game:&mut RunManager,mut decision:DecisionId)->Result<()>{
    // Boxed, as Replay's: the encoder is large and requests keep to a 2 MiB stack.
    let mut encoder=Box::new(NativeEncoder::new());let mut obs=Box::new(NativeObsV1::new());
    encoder.encode_solo(game,decision,&mut obs).map_err(|_|fail("NATIVE_OBSERVATION_FAILED"))?;
    let slot={
        let v=obs.view().map_err(|_|fail("NATIVE_OBSERVATION_FAILED"))?;
        (0..v.candidate_len).filter(|&i|v.candidates.sampleable(i,v.candidate_len)).find(|&i|
            obs.binding(i,decision,1).is_ok_and(|b|b.command==Command::Solo(SoloCommand::OpenTreasure)))
            .ok_or_else(||fail("ORIGINAL_INPUT_HAS_NO_EXACT_NATIVE_ACTION"))?
    };
    encoder.dispatch_solo(game,&mut decision,&mut obs,slot).map_err(|_|fail("NATIVE_ACTION_REJECTED"))?;
    Ok(())
}

impl<'a> Replay<'a>{
    /// Continues `live` over `recording`: the inputs it processed, possibly followed by new ones.
    fn resume(recording:&'a Recording,live:Live,encoder:Box<NativeEncoder>)->Self{
        let Live{game,decision,history,group,backings,mut done,mut finished,steps,boundaries,floors,seq}=live;
        let n=recording.payload["actions"].as_array().unwrap().len();
        done.resize(n,false);finished.resize(n,false);
        Self{live:true,recording,game,encoder,obs:Box::new(NativeObsV1::new()),decision,history,group,backings,
            done,finished,steps,boundaries,floors,seq,inputs_done:false}
    }
    fn suspend(self)->(Live,Box<NativeEncoder>){
        let Self{game,decision,history,group,backings,done,finished,steps,boundaries,floors,seq,encoder,..}=self;
        (Live{game,decision,history,group,backings,done,finished,steps,boundaries,floors,seq},encoder)
    }
}

/// The run before its first input.
#[inline(never)]
pub(crate) fn live_start(recording:&Recording)->Result<Live>{Ok(Replay::new(recording)?.suspend().0)}

/// Drives `live` through the inputs it has not processed yet. Always complete (`true`): only
/// a party reward stops early (party::live_drive).
#[inline(never)]
pub(crate) fn live_drive(recording:&Recording,live:Live,encoder:Box<NativeEncoder>)->Result<(Live,Box<NativeEncoder>,bool)>{
    let mut replay=Replay::resume(recording,live,encoder);
    replay.drive().map_err(|mut e|{if e.seq.is_none(){e.seq=Some(replay.seq);}e})?;
    let (live,encoder)=replay.suspend();
    Ok((live,encoder,true))
}

/// The native steps a live input appended to the inputs `live` processed adds.
#[inline(never)]
pub(crate) fn live_probe(recording:&Recording,live:&Live,encoder:Box<NativeEncoder>)->Result<Vec<ReplayStep>>{
    let count=live.steps.len();
    let mut replay=Replay::resume(recording,live.clone(),encoder);
    replay.drive().map_err(|mut e|{if e.seq.is_none(){e.seq=Some(replay.seq);}e})?;
    Ok(replay.steps.split_off(count))
}

/// The decision after `prefix`, native steps taken from `live`'s own decision (a live
/// option's leading clicks, `LiveMirror::pending_after`); `live`'s decision when it is empty.
#[inline(never)]
pub(crate) fn live_pending(live:&Live,mut encoder:Box<NativeEncoder>,prefix:&[ReplayStep])
    ->Result<(Vec<crate::live::Pending>,crate::live::LiveRun)>{
    let mut obs=Box::new(NativeObsV1::new());
    let (mut game,mut decision)=(live.game.clone(),live.decision);
    for step in prefix {
        encoder.encode_solo(&game,decision,&mut obs).map_err(|_|fail("NATIVE_OBSERVATION_FAILED"))?;
        let legal={
            let v=obs.view().map_err(|_|fail("NATIVE_OBSERVATION_FAILED"))?;
            v.status==DecisionStatus::Actionable&&step.candidate_slot<v.candidate_len
                &&v.candidates.sampleable(step.candidate_slot,v.candidate_len)
        }&&obs.binding(step.candidate_slot,decision,1).is_ok_and(|b|b.command==step.command);
        if !legal {return Err(fail("LIVE_OPTION_NOT_LEGAL"));}
        encoder.dispatch_solo(&mut game,&mut decision,&mut obs,step.candidate_slot)
            .map_err(|_|fail("NATIVE_ACTION_REJECTED"))?;
    }
    encoder.encode_solo(&game,decision,&mut obs).map_err(|_|fail("NATIVE_OBSERVATION_FAILED"))?;
    let pending=vec![crate::live::Pending::new(obs,decision,1)?];
    Ok((pending,crate::live::LiveRun::Solo(game)))
}
