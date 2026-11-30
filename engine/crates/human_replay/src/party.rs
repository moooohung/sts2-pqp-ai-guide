//! Production original-input party replay. No samples are admitted on a
//! missing boundary, unsupported fold, illegal command, or state divergence.
use serde_json::{Value,json};
use sts2_native_obs::*;
use sts2_native_obs::reward::{Reward,State,Outcome,credit,party_objective_complete};
use sts2_sim::{combat::Combat,run::{NativeShopKind,mp::{MpRun,MpPhase,PlayerSpec},replay_view::ReplayCheckpointView}};
use crate::{recording::Recording,checkpoint::{self,Mismatch},folding::{self,CardIdentity,CardRewardChoice}};

#[derive(Debug,Clone)]
pub struct Failure {pub code:&'static str,pub seq:Option<usize>,pub path:String}
impl From<Mismatch> for Failure {
    fn from(e:Mismatch)->Self{Self{code:e.code,seq:None,path:e.path}}
}
type Result<T>=std::result::Result<T,Failure>;
pub(crate) fn fail(code:&'static str)->Failure{Failure{code,seq:None,path:String::new()}}
/// Replays are viewable at A0-A10; only explicit A10 recordings may become training samples.
pub(crate) fn require_training_ascension(recording:&Recording)->Result<()>{
    if recording.payload["ascension"].as_u64()==Some(10) {Ok(())}
    else {Err(Failure{code:"TRAINING_ASCENSION_REQUIRED",seq:None,path:"ascension".into()})}
}
pub(crate) fn index(v:&Value)->Result<u32>{
    v.as_u64().and_then(|n|u32::try_from(n).ok()).ok_or_else(||fail("INVALID_ORIGINAL_INDEX"))
}
fn identity(v:&Value)->Result<CardIdentity>{
    Ok(CardIdentity{id:v["id"].as_str().ok_or_else(||fail("MISSING_CARD_ID"))?.to_owned(),
        upgrade:index(&v["upgrade"])?})
}
fn from_fold(e:folding::FoldError)->Failure{fail(e.code())}

#[derive(Debug,Clone)]
pub struct ReplayStep {
    pub actor:u8,pub command:Command,pub candidate_slot:usize,pub source_seq:usize,
    pub forced:bool,pub floor:u32,pub terminal:bool,
}
/// Borrowed NativeObsV1 view accepted directly by trainer NativeInput::pack_view.
/// `chosen_action_index` indexes the original candidates; `position` indexes
/// the compact legal slots, as native_run::Sample.position does.
pub struct RolloutSample<'a> {
    pub observation:ObservationView<'a>,pub legal_mask:Vec<bool>,
    pub chosen_action_index:usize,pub position:usize,
    pub reward:f32,pub terminal:bool,pub seat:u8,
}
#[derive(Debug,Clone)]
pub(crate) enum Op {Advance,Action(usize)}
pub struct VerifiedParty<'a> {
    recording:&'a Recording,steps:Vec<ReplayStep>,ops:Vec<Op>,boundaries:usize,floors:usize,
}
impl VerifiedParty<'_> {
    pub fn steps(&self)->&[ReplayStep]{&self.steps}
    pub fn checked_boundaries(&self)->usize{self.boundaries}
    pub fn checked_floors(&self)->usize{self.floors}
    pub fn recording(&self)->&Recording{self.recording}
    /// `reward` is the trainer's own contract (training_config.reward).
    /// Mirrors native_run: each action's transition runs through the native
    /// automatic advancement that follows it, seat rewards go to each seat's
    /// latest sample (reward::credit), a new sample takes its seat's pending
    /// credit, and each seat's final sample is terminal.
    /// No observation is emitted before this entire run has been verified.
    pub fn rollout(&self,reward:&Reward,
        mut emit:impl FnMut(RolloutSample<'_>))->Result<()> {
        reward.validate().map_err(|_|fail("INVALID_REWARD_CONFIG"))?;
        let seats=self.recording.party.len();
        let mut rewards=vec![0f32;self.steps.len()];
        let mut terminal=vec![false;self.steps.len()];
        let mut last=vec![None;seats];
        let mut pending=vec![0f32;seats];
        {
            let mut game=fresh(self.recording)?;
            let mut encoder=NativeEncoder::new();
            let mut obs=Box::new(NativeObsV1::new());
            let mut decision=DecisionId{episode:self.recording.numeric_seed.unwrap(),generation:0,actor:0};
            let mut open:Option<(usize,State)>=None;
            let settle=|i:usize,before:&State,game:&MpRun,rewards:&mut [f32],last:&[Option<usize>],pending:&mut [f32]|->Result<()>{
                let s=&self.steps[i];
                let outcome=s.terminal.then(||if party_objective_complete(game){Outcome::Won}else{Outcome::Death});
                let t=reward.transition_outcome(before,&State::party(game),outcome);
                if !t.team_reward.is_finite(){return Err(fail("INVALID_REWARD_CONFIG"));}
                credit(&t.seat_rewards[..seats],last.iter().copied(),pending,|k,r|rewards[k]+=r);
                Ok(())
            };
            for op in &self.ops {
                match *op {
                    Op::Advance=>{NativeEncoder::advance_multiplayer(&mut game,&mut decision)
                        .map_err(|_|fail("VERIFIED_PLAN_REPLAY_FAILED"))?;}
                    Op::Action(i)=>{
                        if let Some((k,before))=open.take(){settle(k,&before,&game,&mut rewards,&last,&mut pending)?;}
                        let s=&self.steps[i];decision.actor=s.actor;
                        let net=s.actor as u64+1;
                        encoder.encode_multiplayer(&game,decision,net,&mut obs)
                            .map_err(|_|fail("VERIFIED_PLAN_REPLAY_FAILED"))?;
                        let actor=s.actor as usize;
                        rewards[i]+=std::mem::take(&mut pending[actor]);last[actor]=Some(i);
                        open=Some((i,State::party(&game)));
                        encoder.dispatch_multiplayer(&mut game,&mut decision,net,&mut obs,s.candidate_slot)
                            .map_err(|_|fail("VERIFIED_PLAN_REPLAY_FAILED"))?;
                    }
                }
            }
            if let Some((k,before))=open.take(){settle(k,&before,&game,&mut rewards,&last,&mut pending)?;}
        }
        if pending.iter().any(|r|*r!=0.) {return Err(fail("UNASSIGNED_SEAT_REWARD"));}
        for i in last.into_iter().flatten(){terminal[i]=true;}
        let mut game=fresh(self.recording)?;
        let mut encoder=NativeEncoder::new();
        let mut obs=Box::new(NativeObsV1::new());
        let mut decision=DecisionId{episode:self.recording.numeric_seed.unwrap(),generation:0,actor:0};
        for op in &self.ops {
            match *op {
                Op::Advance=>{NativeEncoder::advance_multiplayer(&mut game,&mut decision)
                    .map_err(|_|fail("VERIFIED_PLAN_REPLAY_FAILED"))?;}
                Op::Action(i)=>{
                    let s=&self.steps[i];decision.actor=s.actor;
                    let net=s.actor as u64+1;
                    encoder.encode_multiplayer(&game,decision,net,&mut obs)
                        .map_err(|_|fail("VERIFIED_PLAN_REPLAY_FAILED"))?;
                    let view=obs.view().map_err(|_|fail("NATIVE_OBSERVATION_FAILED"))?;
                    let mask:Vec<_>=(0..view.candidate_len).map(|k|
                        view.candidates.sampleable(k,view.candidate_len)).collect();
                    let binding=obs.binding(s.candidate_slot,decision,net)
                        .map_err(|_|fail("VERIFIED_PLAN_REPLAY_FAILED"))?;
                    if !mask.get(s.candidate_slot).copied().unwrap_or(false)||binding.command!=s.command {
                        return Err(fail("VERIFIED_PLAN_REPLAY_FAILED"));
                    }
                    emit(RolloutSample{observation:view,position:mask[..s.candidate_slot].iter().filter(|b|**b).count(),
                        legal_mask:mask,chosen_action_index:s.candidate_slot,reward:rewards[i],
                        terminal:terminal[i],seat:s.actor});
                    encoder.dispatch_multiplayer(&mut game,&mut decision,net,&mut obs,s.candidate_slot)
                        .map_err(|_|fail("VERIFIED_PLAN_REPLAY_FAILED"))?;
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone)]
struct Group {actor:usize,floor:i32,pending:bool,start:usize,end:usize}
#[derive(Default,Clone)]
struct Ledger {values:Vec<Value>,groups:Vec<Group>}
impl Ledger {
    fn take_card(row: &mut Value, index: usize) -> Result<()> {
        let cards = row["cards"].as_array_mut().ok_or_else(|| fail("MISSING_CARD_OFFER"))?;
        if index >= cards.len() { return Err(fail("CARD_REWARD_INDEX_OUT_OF_RANGE")); }
        cards.remove(index);
        Ok(())
    }

    fn prepare(&mut self,run:&MpRun,actor:usize,expected:&Value)->Result<()> {
        let all=expected.as_array().ok_or_else(||fail("MISSING_REWARD_CHECKPOINT"))?;
        if all.len()<self.values.len(){return Err(fail("REWARD_HISTORY_SHRANK"));}
        if all.len()==self.values.len(){return Ok(());}
        let floor=run.world.run.total_floor;
        let mut group=Vec::new();
        let pending;
        if let Some(reward)=run.relic_rewards[actor] {
            pending=true;
            group.push(json!({"kind":"RelicReward","selected":false,"cards":[],"model":reward.name()}));
        }else if run.phase==MpPhase::Neow {
            // A Neow relic's RewardsCmd.OfferCustom set in creation order (Kaleidoscope.cs:33-50
            // two CardRewards; LostCoffer.cs:17-23 CardReward, PotionReward).
            pending=false;
            for cards in run.neow_card_rewards(actor) {
                group.push(json!({"kind":"CardReward","selected":false,
                    "cards":cards.iter().map(checkpoint::card).collect::<std::result::Result<Vec<_>,_>>()?}));
            }
            if let Some(p)=run.neow_potion_rewards[actor] {
                group.push(json!({"kind":"PotionReward","selected":false,"cards":[],"model":checkpoint::potion_name(p)}));
            }
        }else if let Some(rewards)=&run.rewards {
            pending=false;
            let r=&rewards[actor];
            if !r.extra_cards.is_empty()||!r.extra_potions.is_empty()||!r.extra_relics.is_empty()||
                r.special_cards.iter().any(Option::is_none){return Err(fail("UNSUPPORTED_EXTRA_REWARD_ORDER"));}
            // The room-end RewardsSet in RewardsSetIndex order: Gold 1, Potion 2, SpecialCard 4, Card 5.
            for &amount in &r.gold {group.push(json!({"kind":"GoldReward","selected":false,"cards":[],"gold":amount}));}
            if let Some(p)=r.potion {
                group.push(json!({"kind":"PotionReward","selected":false,"cards":[],"model":checkpoint::potion_name(p)}));
            }
            for card in r.special_cards.iter().flatten() {
                group.push(json!({"kind":"SpecialCardReward","selected":false,"cards":[checkpoint::card(card)?]}));
            }
            if !r.cards.is_empty() {
                group.push(json!({"kind":"CardReward","selected":false,
                    "cards":r.cards.iter().map(checkpoint::card).collect::<std::result::Result<Vec<_>,_>>()?}));
            }
        }else{return Err(fail("UNREPRESENTABLE_REWARD_OFFER"));}
        if self.groups.iter().any(|g|g.actor==actor&&g.floor==floor&&g.pending==pending) {
            return Err(fail("AMBIGUOUS_REWARD_GROUP"));
        }
        let mut native=Value::Array(group.clone());checkpoint::normalize(&mut native);
        checkpoint::compare(&native,&Value::Array(all[self.values.len()..].to_vec()))?;
        let start=self.values.len();self.values.extend(group);
        self.groups.push(Group{actor,floor,pending,start,end:self.values.len()});
        Ok(())
    }
    /// A Neow reward selection: its MpSelectNeowCard/MpSelectNeowPotion commands also answer
    /// non-reward choose-a-card screens (MassiveScroll), so the replay names the reward.
    fn select_neow(&mut self,actor:usize,kind:&str,card:Option<usize>)->Result<()> {
        let g=self.groups.iter().rev().find(|g|g.actor==actor&&!g.pending)
            .ok_or_else(||fail("REWARD_SELECTION_WITHOUT_OFFER"))?;
        let r=self.values[g.start..g.end].iter_mut().find(|r|r["kind"]==kind&&r["selected"]==false)
            .ok_or_else(||fail("REWARD_ALREADY_CONSUMED"))?;
        if let Some(i)=card {
            Self::take_card(r, i)?;
        }
        r["selected"]=true.into();Ok(())
    }
    fn apply(&mut self,actor:usize,command:Command)->Result<()> {
        let pending=matches!(command,Command::MpRelicReward{..});
        if !matches!(command,Command::MpTakeCard{..}|Command::MpTakeGold{..}|Command::MpRelicReward{..}|
            Command::MpSacrificeCardReward{..}|Command::MpTakeSpecialCard{..}) {
            return Ok(());
        }
        let g=self.groups.iter().rev().find(|g|g.actor==actor&&g.pending==pending)
            .ok_or_else(||fail("REWARD_SELECTION_WITHOUT_OFFER"))?;
        let group=&mut self.values[g.start..g.end];
        match command {
            Command::MpTakeCard{index}=>{
                let r=group.iter_mut().find(|r|r["kind"]=="CardReward"&&r["selected"]==false)
                    .ok_or_else(||fail("CARD_REWARD_ALREADY_CONSUMED"))?;
                Self::take_card(r, index as usize)?;
                r["selected"]=true.into();
            }
            Command::MpTakeGold{index}=>{
                let r=group.iter_mut().filter(|r|r["kind"]=="GoldReward").nth(index as usize)
                    .ok_or_else(||fail("GOLD_REWARD_INDEX_OUT_OF_RANGE"))?;
                r["selected"]=true.into();
            }
            Command::MpRelicReward{accept:true}=>{
                for r in group {if r["kind"]=="RelicReward"{r["selected"]=true.into();}}
            }
            // PaelsWing's SACRIFICE is EndSelectionAndCompleteReward: the CardReward completes
            // with its cards still on it (CardReward.cs OnSelect).
            Command::MpSacrificeCardReward{..}=>{
                let r=group.iter_mut().find(|r|r["kind"]=="CardReward"&&r["selected"]==false)
                    .ok_or_else(||fail("CARD_REWARD_ALREADY_CONSUMED"))?;
                r["selected"]=true.into();
            }
            // SpecialCardReward.OnSelect keeps its card on the button; only IsSelected flips.
            // `reward_index` is the set position (rewards.rs special_card_reward_index), which
            // is this group's position: the group lists the set in the same order.
            Command::MpTakeSpecialCard{reward_index}=>{
                let r=group.get_mut(reward_index as usize).filter(|r|r["kind"]=="SpecialCardReward"&&r["selected"]==false)
                    .ok_or_else(||fail("SPECIAL_CARD_ALREADY_CONSUMED"))?;
                r["selected"]=true.into();
            }
            _=>return Err(fail("UNSUPPORTED_REWARD_SKIP")),
        }
        Ok(())
    }
}

pub(crate) fn fresh(recording:&Recording)->Result<MpRun>{
    if !recording.is_v2(){return Err(fail("V1_READ_ONLY_NOT_NATIVE_TRAINING"));}
    if !(2..=4).contains(&recording.party.len()){return Err(fail("PARTY_SIZE_UNSUPPORTED"));}
    let specs:Vec<_>=recording.party.iter().enumerate().map(|(seat,&character)|
        PlayerSpec{net_id:seat as u64+1,character}).collect();
    let mut run=MpRun::from_numeric_seed(recording.numeric_seed.ok_or_else(||fail("MISSING_NUMERIC_SEED"))?,
        &specs,recording.payload["ascension"].as_i64().ok_or_else(||fail("INVALID_ASCENSION"))?
            .try_into().map_err(|_|fail("INVALID_ASCENSION"))?)
        .map_err(|_|fail("NATIVE_INITIALIZATION_FAILED"))?;
    if recording.fake_multiplayer {
        let local=recording.payload["local_seat"].as_u64().ok_or_else(||fail("INVALID_LOCAL_SEAT"))? as usize;
        run.set_fake_multiplayer(local).map_err(|_|fail("INVALID_LOCAL_SEAT"))?;
    }
    Ok(run)
}
fn view<'a>(run:&'a MpRun,closed:&'a Option<Box<Combat>>,local:usize)->Result<ReplayCheckpointView<'a>>{
    let mut v=run.checkpoint_view(local).map_err(|_|fail("NATIVE_CHECKPOINT_UNAVAILABLE"))?;
    if v.combat.is_none()&&matches!(v.run.room_type,sts2_sim::tables::RoomType::Monster|
        sts2_sim::tables::RoomType::Elite|sts2_sim::tables::RoomType::Boss) {
        v.combat=closed.as_deref();
    }
    // Each Player keeps its PlayerCombatState (energy, stars, emptied piles) after the combat
    // room until the next combat (a6cc282c mp-merchant seq 169: Shop rows keep seat energy).
    if v.player_combat.is_none() {v.player_combat=closed.as_deref();}
    Ok(v)
}

struct Replay<'a> {
    live:bool,
    // Driving one live option (`live_probe`): its native steps, not a consumed input.
    probing:bool,
    // Boxed: the encoder is large, and each by-value move of a replay would otherwise copy it
    // through the advisor's stack.
    recording:&'a Recording,run:MpRun,encoder:Box<NativeEncoder>,obs:Box<NativeObsV1>,decision:DecisionId,
    closed:Option<Box<Combat>>,ledger:Ledger,steps:Vec<ReplayStep>,ops:Vec<Op>,
    processed:Vec<bool>,finished:Vec<bool>,children:Vec<Vec<usize>>,boundaries:usize,local:usize,current_seq:usize,floors:usize,
    inputs_done:bool,
}
impl<'a> Replay<'a> {
    fn new(recording:&'a Recording)->Result<Self>{
        let count=recording.payload["actions"].as_array().ok_or_else(||fail("MISSING_ACTIONS"))?.len();
        let mut children=vec![Vec::new();count];
        for (i,row) in recording.payload["actions"].as_array().unwrap().iter().enumerate() {
            if let Some(parent)=row["parent_seq"].as_u64(){children[parent as usize].push(i);}
        }
        Ok(Self{live:false,probing:false,recording,run:fresh(recording)?,encoder:Box::new(NativeEncoder::new()),obs:Box::new(NativeObsV1::new()),
            decision:DecisionId{episode:recording.numeric_seed.unwrap(),generation:0,actor:0},closed:None,ledger:Ledger::default(),
            steps:Vec::new(),ops:Vec::new(),processed:vec![false;count],finished:vec![false;count],
            children,boundaries:0,local:recording.payload["local_seat"].as_u64().unwrap() as usize,current_seq:0,floors:0,
            inputs_done:false})
    }
    fn certify_floor(&mut self)->Result<()> {
        if self.live {return Ok(());}
        let rows=self.recording.payload["floor_digests"].as_array()
            .ok_or_else(||fail("MISSING_FLOOR_CERTIFICATE"))?;
        let floor=self.run.world.run.total_floor;
        if self.floors>0&&rows[self.floors-1]["floor"].as_i64()==Some(floor as i64) {
            return Ok(());
        }
        let row=rows.get(self.floors).ok_or_else(||fail("MISSING_FLOOR_CERTIFICATE"))?;
        if row["floor"].as_i64()!=Some(floor as i64)||
            row["act"].as_i64()!=Some(self.run.world.run.act_index as i64+1) {
            return Err(fail("FLOOR_CERTIFICATE_ORDER_MISMATCH"));
        }
        // Floor capture runs inside the entering top-level input, before that
        // row is appended by LiveRunSession.Add; no input may be reordered.
        if row["after_action"].as_i64()!=Some(self.current_seq as i64-1) {
            return Err(fail("FLOOR_ACTION_INDEX_MISMATCH"));
        }
        let entry=if self.run.combat().is_some() {
            Some(self.run.room_entry_checkpoint_combat().map_err(|_|fail("ROOM_ENTRY_VIEW_UNAVAILABLE"))?)
        }else{None};
        let mut v=view(&self.run,&self.closed,self.local)?;
        if let Some(entry)=&entry {
            v.run=&entry.run;v.combat=Some(entry);v.player_combat=Some(entry);
            for (seat,p) in v.seats.iter_mut().enumerate() {
                p.hp=entry.cr(seat as u8).hp;p.max_hp=entry.cr(seat as u8).max_hp;
                p.relics=entry.run.relics.iter().filter(|r|r.owner==seat as u8).collect();
            }
        }
        let state=checkpoint::project_state(&v,&self.ledger.values,self.local)?;
        checkpoint::compare(&state,&row["state"])?;
        self.floors+=1;Ok(())
    }
    fn advance(&mut self)->Result<()> {
        if self.run.phase==MpPhase::Rewards&&self.run.rewards.is_none() {
            self.closed=self.run.combat().map(|c|Box::new(c.clone()));
        }
        NativeEncoder::advance_multiplayer(&mut self.run,&mut self.decision)
            .map_err(|_|fail("NATIVE_AUTOMATIC_EFFECT_FAILED"))?;
        self.ops.push(Op::Advance);Ok(())
    }
    fn before(&mut self,seq:usize,actor:usize)->Result<()> {
        let expected=&self.recording.payload["actions"][seq]["before"];
        if !expected.is_object(){return Err(fail("MISSING_NATIVE_BOUNDARY_CHECKPOINT"));}
        self.ledger.prepare(&self.run,actor,&expected["rewards"])?;
        let projected=checkpoint::project(&view(&self.run,&self.closed,self.local)?,&self.ledger.values,self.local)?;
        checkpoint::compare(&projected,expected)?;self.boundaries+=1;
        self.certify_floor()?;Ok(())
    }
    fn execute(&mut self,seq:usize,actor:usize,command:Command,forced:bool)->Result<()> {
        if self.steps.len()>=100_000{return Err(fail("NATIVE_SAMPLE_LIMIT"));}
        self.decision.actor=actor as u8;
        let net=actor as u64+1;
        self.encoder.encode_multiplayer(&self.run,self.decision,net,&mut self.obs)
            .map_err(|_|fail("NATIVE_OBSERVATION_FAILED"))?;
        let v=self.obs.view().map_err(|_|fail("NATIVE_OBSERVATION_FAILED"))?;
        if v.status!=DecisionStatus::Actionable{return Err(fail("ORIGINAL_INPUT_HAS_NO_NATIVE_DECISION"));}
        let legal:Vec<_>=(0..v.candidate_len).filter(|&i|v.candidates.sampleable(i,v.candidate_len)).collect();
        let matches:Vec<_>=legal.iter().copied().filter(|&i|
            self.obs.binding(i,self.decision,net).is_ok_and(|b|b.command==command)).collect();
        if matches.len()!=1{return Err(fail("ORIGINAL_INPUT_HAS_NO_EXACT_NATIVE_ACTION"));}
        if forced&&legal.len()!=1{return Err(fail("AUTOMATIC_NATIVE_ACTION_IS_NOT_FORCED"));}
        let slot=matches[0];
        self.encoder.dispatch_multiplayer(&mut self.run,&mut self.decision,net,&mut self.obs,slot)
            .map_err(|_|fail("NATIVE_ACTION_REJECTED"))?;
        self.ledger.apply(actor,command)?;
        self.ops.push(Op::Action(self.steps.len()));
        self.steps.push(ReplayStep{actor:actor as u8,command,candidate_slot:slot,source_seq:seq,forced,
            floor:self.run.world.run.total_floor.max(0) as u32,terminal:self.run.phase==MpPhase::RunOver});
        Ok(())
    }
    fn shows(&self,run:&MpRun,expected:&Value,state:bool)->Result<bool> {
        let v=view(run,&self.closed,self.local)?;
        let projected=if state {checkpoint::project_state(&v,&self.ledger.values,self.local)?}
            else {checkpoint::project(&v,&self.ledger.values,self.local)?};
        Ok(checkpoint::compare(&projected,expected).is_ok())
    }
    /// MendRestSiteOption.OnSelect picks its target inside the RestOption input, and the
    /// recorder writes no row for the pick: the target is the one whose heal `expected` shows
    /// (the RestOption's own `after`, or the next row's `before` where rows arrive before their
    /// `after`). With `defer`, a checkpoint that still shows no heal leaves the pick open.
    /// Targets reaching the same state are the same outcome; differing ones are refused.
    fn place_unrecorded_mend(&mut self,seq:usize,seat:usize,expected:&Value,state:bool,defer:bool)->Result<()> {
        let net=seat as u64+1;
        let Some(targets)=self.run.rest_mend_targets(net,seat).ok().flatten().map(<[usize]>::to_vec) else {return Ok(())};
        if defer&&self.shows(&self.run,expected,state)? {return Ok(());}
        let mut matched=Vec::new();
        for target in targets {
            let mut run=self.run.clone();
            if run.select_rest_mend(net,seat,Some(target)).is_ok()&&self.shows(&run,expected,state)? {matched.push((target,run));}
        }
        let target=matched.first().ok_or_else(||fail("MEND_TARGET_UNRESOLVED"))?.0;
        if matched.len()>1&&matched.iter().any(|(_,run)|format!("{run:?}")!=format!("{:?}",matched[0].1)) {
            return Err(fail("MEND_TARGET_AMBIGUOUS"));
        }
        self.execute(seq,seat,Command::MpRestMend{target:Some(target as u8)},false)
    }
    /// RewardsSetSynchronizer.CompleteRewardsSetIfNecessary (RewardsSetSynchronizer.cs:240)
    /// completes the set on its last selection; the screen's unrecorded proceed forfeits
    /// nothing. A live option's probe stops at its own pick, the decision the advisor answers.
    fn complete_rewards(&mut self,seq:usize,actor:usize)->Result<()> {
        if !self.probing&&self.run.rewards.as_ref().is_some_and(|r|r[actor].all_selected()) {
            self.execute(seq,actor,Command::MpProceedRewards,false)?;
        }
        Ok(())
    }
    fn finish(&mut self,mut seq:usize)->Result<()> {
        self.processed[seq]=true;
        loop {
            if self.children[seq].iter().any(|&c|!self.finished[c]){break;}
            let row=&self.recording.payload["actions"][seq];
            // Selector-return snapshots precede their suspended parent resuming;
            // the top-level parent's completion is the matching native boundary.
            // A lethal play can return before original AfterCombatVictory
            // continuations (e.g. BurningBlood.cs:18-24) finish. Native dispatch
            // already runs these effects. The next input/terminal checkpoint
            // is the settled boundary for that folded transition.
            if !self.live&&row["parent_seq"].is_null()&&row["action"]["kind"]!="EndTurn"&&
                !self.run.combat().is_some_and(|c|c.is_over) {
                // A Neow relic's reward set is offered inside its own input.
                if self.run.phase==MpPhase::Neow {
                    let actor=index(&row["action"]["player"])? as usize;
                    self.ledger.prepare(&self.run,actor,&row["after"]["replay"]["rewards"])
                        .map_err(|mut e|{e.seq=Some(seq);e})?;
                }
                let projected=checkpoint::project_state(&view(&self.run,&self.closed,self.local)?,
                    &self.ledger.values,self.local)?;
                checkpoint::compare(&projected,&row["after"]).map_err(|e|{
                    let mut e:Failure=e.into();e.seq=Some(seq);e
                })?;self.boundaries+=1;
                self.certify_floor()?;
            }
            self.finished[seq]=true;
            let Some(parent)=row["parent_seq"].as_u64() else{break};
            seq=parent as usize;
            if !self.processed[seq]{break;}
        }
        Ok(())
    }
    fn drive(&mut self)->Result<()>{
        let count=self.processed.len();
        for seq in 0..count {
            self.current_seq=seq;
            if self.processed[seq]{continue;}
            self.advance()?;
            let row=&self.recording.payload["actions"][seq];
            let a=&row["action"];
            let actor=a["player"].as_u64().unwrap() as usize;
            let kind=a["kind"].as_str().unwrap();
            if self.live {
                // Live rows arrive before their `after`: an open Mend pick is placed by the first
                // later row whose `before` shows its heal; the seat's own next row closes it.
                for seat in 0..self.recording.party.len() {
                    if !(kind=="MendTarget"&&seat==actor) {
                        self.place_unrecorded_mend(seq,seat,&row["before"],false,seat!=actor)?;
                    }
                }
            }
            if kind=="Move"&&a["sync_kind"]=="map_travel" {
                let coord=(a["coord"][0].as_i64(),a["coord"][1].as_i64());
                let actual=self.run.world.run.coord.map(|(x,y)|(Some(x as i64),Some(y as i64)));
                if actual!=Some(coord){return Err(fail("AUTOMATIC_MAP_TRAVEL_DIVERGENCE"));}
                // Original MoveToMapCoordAction is queued by the last vote.
                // Its own return can precede combat setup finishing, whereas
                // the vote's awaited return and next player input are settled.
                // It realizes no additional native decision: the preceding
                // MpMove and following before-checkpoint verify this fold.
                self.processed[seq]=true;self.finished[seq]=true;continue;
            }
            if kind=="SkipPotion" || (kind=="SkipRewards"&&a["reward_type"]=="special_card") {
                // Reward.OnSkipped rows are written by the room exit (RewardsSetSynchronizer
                // .SkipRewardsSet): a seat's first one is that seat's proceed.
                if self.run.rewards.as_ref().is_some_and(|r|!r[actor].completed) {
                    self.execute(seq,actor,Command::MpProceedRewards,false)?;
                }
                self.finish(seq)?;continue;
            }
            if kind=="Choose"&&!row["parent_seq"].is_null()&&self.run.phase==MpPhase::Combat&&
                self.run.combat().is_some_and(|c|c.pending_choice_for_player(actor as u8).is_none())&&
                self.recording.payload["actions"][row["parent_seq"].as_u64().unwrap() as usize]["action"]["card"]["id"]!="HEADBUTT" {
                // As solo: a selector with no more candidates than MinSelect returns them without
                // a picker (CardSelectCmd.cs:157-160,520-523: Prepared with one card in hand); the
                // recorder's mid-play Choose row is part of its parent, whose after-checkpoint
                // certifies the result.
                self.finish(seq)?;continue;
            }
            if kind=="Choose" {
                let parent=row["parent_seq"].as_u64().ok_or_else(||fail("SELECTOR_WITHOUT_PARENT"))? as usize;
                let p=&self.recording.payload["actions"][parent];
                if p["action"]["card"]["id"]=="HEADBUTT"&&
                    self.run.combat().is_some_and(|c|c.pending_choice_for_player(actor as u8).is_none()) {
                    let offered=row["before"]["players"][actor]["discard"].as_array()
                        .ok_or_else(||fail("MISSING_SELECTOR_OFFER"))?;
                    if p["before"]["players"][actor]["discard"]!=Value::Array(offered.clone()) {
                        return Err(fail("FOLD_ORDER_DEPENDENT_SELECTOR"));
                    }
                    let offered=offered.iter().map(identity).collect::<Result<Vec<_>>>()?;
                    let selected=a["cards"].as_array().ok_or_else(||fail("MISSING_SELECTOR_RESULT"))?
                        .iter().map(identity).collect::<Result<Vec<_>>>()?;
                    folding::fold_forced_headbutt(&offered,&selected).map_err(from_fold)?;
                    self.finish(seq)?;continue;
                }
            }
            if kind=="PickRelicReward"&&a["sync_kind"]=="treasure_pick" {
                // TreasureRoomRelicSynchronizer.AwardRelics result rows: one per awarded seat,
                // each written while the awards are still being applied (their snapshots are
                // mid-award). They name the relic the native award gave that seat; the vote's
                // after-checkpoint certifies the settled award.
                let last=self.run.roster.players()[actor].relics.last().map(|r|json!(r.id.name()));
                if self.run.phase==MpPhase::Treasure||last!=Some(a["relic_id"].clone()) {
                    return Err(fail("TREASURE_AWARD_MISMATCH"));
                }
                self.processed[seq]=true;self.finished[seq]=true;
                if let Some(parent)=row["parent_seq"].as_u64().map(|p|p as usize).filter(|&p|self.processed[p]) {
                    self.finish(parent)?;
                }
                continue;
            }
            if kind=="PickRelicReward"&&a["sync_kind"]=="treasure_vote"&&self.run.phase==MpPhase::Treasure
                &&!self.run.native_treasure_opened(actor) {
                // The chest click (OneOffSynchronizer.DoTreasureRoomRewards) is not recorded; the
                // vote's before-checkpoint already holds its gold roll.
                self.execute(seq,actor,Command::MpOpenTreasure,false)?;
            }
            self.before(seq,actor)?;
            let command=match kind {
                "PickRelicReward" if a["sync_kind"]=="treasure_vote"=>{
                    let i=index(&a["reward_index"])?;
                    if self.run.treasure_relics.get(i as usize).map(|r|json!(r.name()))!=Some(a["relic_id"].clone()){
                        return Err(fail("TREASURE_RELIC_IDENTITY_MISMATCH"));
                    }
                    Command::MpVoteTreasure{index:Some(i),round:self.run.treasure_round() as u32}
                }
                "EventChoice" if self.run.phase==MpPhase::Event=>{
                    // The seat's own projected options carry the original localization keys.
                    let i=index(&a["index"])? as usize;
                    let options=checkpoint::project(&view(&self.run,&self.closed,actor)?,&self.ledger.values,actor)?
                        ["event_options"].as_array().cloned().unwrap_or_default();
                    let option=options.get(i).ok_or_else(||fail("INVALID_EVENT_OPTION"))?;
                    if option["id"]!=a["option_id"]||option["enabled"]!=true{return Err(fail("EVENT_OPTION_IDENTITY_MISMATCH"));}
                    // The native option is the index among enabled options (encoder/multiplayer.rs).
                    Command::MpEventOption{option:options[..i].iter().filter(|o|o["enabled"]==true).count() as u32}
                }
                "RestOption"=>{
                    let i=index(&a["index"])?;
                    let options=self.run.native_rest_options(actor).ok_or_else(||fail("MISSING_NATIVE_REST_SITE"))?;
                    if options.get(i as usize).map(|o|o.0.legacy_id())!=a["option_id"].as_str(){
                        return Err(fail("REST_OPTION_IDENTITY_MISMATCH"));
                    }
                    self.execute(seq,actor,Command::MpRestOption{index:i},false)?;
                    if !self.live {self.place_unrecorded_mend(seq,actor,&row["after"],true,false)?;}
                    self.finish(seq)?;continue;
                }
                // The live advisor's Mend target pick (GameOptionAdapters.MendTargets): a seat's
                // index, or none for the cancel.
                "MendTarget"=>Command::MpRestMend{target:match &a["index"] {
                    Value::Null=>None,
                    i=>Some(u8::try_from(index(i)?).map_err(|_|fail("INVALID_ORIGINAL_INDEX"))?),
                }},
                // The live advisor's chest button (GameOptionAdapters.Treasure); a seat's own open
                // is not a recorded input (OneOffSynchronizer.DoTreasureRoomRewards).
                "OpenChest" if self.run.phase==MpPhase::Treasure&&!self.run.native_treasure_opened(actor)=>Command::MpOpenTreasure,
                "PickSpecialCard"=>{
                    // The recorder writes the special card's only index 0; the live option omits it.
                    if a["reward_type"]!="special_card"||!(a["index"].is_null()||a["index"]==0) {
                        return Err(fail("CARD_REWARD_KIND_MISMATCH"));
                    }
                    let n=index(&a["reward_index"])? as usize;
                    let g=self.ledger.groups.iter().rev().find(|g|g.actor==actor&&!g.pending)
                        .ok_or_else(||fail("REWARD_SELECTION_WITHOUT_OFFER"))?;
                    let offer=self.ledger.values[g.start..g.end].get(n).ok_or_else(||fail("INVALID_REWARD_INDEX"))?;
                    if offer["kind"]!="SpecialCardReward"||offer["selected"]!=false||offer["cards"]!=json!([a["card"]]) {
                        return Err(fail("SPECIAL_CARD_IDENTITY_MISMATCH"));
                    }
                    Command::MpTakeSpecialCard{reward_index:n as u32}
                }
                "EventChoice"=>{
                    if self.run.phase!=MpPhase::Neow{return Err(fail("FOLD_EVENT_UNSUPPORTED"));}
                    let index=index(&a["index"])?;
                    let relic=self.run.neow[actor].get(index as usize).ok_or_else(||fail("INVALID_EVENT_OPTION"))?;
                    if a["option_id"]!=format!("NEOW.pages.INITIAL.options.{}",relic.name()){
                        return Err(fail("EVENT_OPTION_IDENTITY_MISMATCH"));
                    }
                    Command::MpChooseNeow{option:index}
                }
                "PickRelicReward"=>{
                    if self.run.relic_rewards[actor].map(|r|json!(r.name()))!=Some(a["relic_id"].clone()){
                        return Err(fail("RELIC_REWARD_IDENTITY_MISMATCH"));
                    }
                    Command::MpRelicReward{accept:true}
                }
                "OpenReward" if self.run.phase==MpPhase::Neow=>{
                    // The native Neow card reward is already its card screen: the open and its
                    // PickCard child are one selection.
                    let children:Vec<_>=self.children[seq].iter().copied().filter(|&i|
                        self.recording.payload["actions"][i]["action"]["kind"]=="PickCard").collect();
                    if children.len()!=1{return Err(fail("FOLD_MISSING_REWARD_CHOICE"));}
                    let c=&self.recording.payload["actions"][children[0]]["action"];
                    let actual=self.run.neow_cards[actor].as_deref().ok_or_else(||fail("MISSING_NATIVE_REWARDS"))?
                        .iter().map(checkpoint::card).collect::<std::result::Result<Vec<_>,_>>()?;
                    if Some(&actual)!=c["offered_cards"].as_array()||c["card"]!=c["offered_cards"][index(&c["index"])? as usize]{
                        return Err(fail("CARD_REWARD_OFFER_MISMATCH"));
                    }
                    let i=index(&c["index"])?;
                    self.execute(seq,actor,Command::MpSelectNeowCard{index:Some(i)},false)?;
                    self.ledger.select_neow(actor,"CardReward",Some(i as usize))?;
                    self.processed[children[0]]=true;self.finished[children[0]]=true;
                    self.finish(seq)?;continue;
                }
                "BuyCard"|"BuyRelic"|"BuyPotion" if self.run.phase==MpPhase::Shop=>{
                    // Party merchant rows name the stocked model and price, not a slot.
                    let offers:Vec<_>=self.run.native_shop_offers(actor).map_err(|_|fail("MISSING_NATIVE_SHOP"))?
                        .filter(|o|!o.sold&&json!(o.price)==a["price"]).filter_map(|o|{
                        let (kind,model)=match o.kind {
                            NativeShopKind::Card=>("BuyCard",o.card.and_then(|c|checkpoint::card(c).ok())),
                            NativeShopKind::Relic=>("BuyRelic",o.relic.map(|r|json!(r.name()))),
                            NativeShopKind::Potion=>("BuyPotion",o.potion.map(|p|json!(checkpoint::potion_name(p)))),
                            NativeShopKind::Removal=>return None,
                        };
                        let recorded=match kind {"BuyCard"=>&a["card"],"BuyRelic"=>&a["relic_id"],_=>&a["potion_id"]};
                        (kind==a["kind"]&&model.as_ref()==Some(recorded)).then_some(o.index as u32)
                    }).collect();
                    let [index]=offers[..] else{return Err(fail("SHOP_ENTRY_IDENTITY_MISMATCH"))};
                    Command::MpMerchant(match a["kind"].as_str() {
                        Some("BuyCard")=>MerchantCommand::BuyCard{index},
                        Some("BuyRelic")=>MerchantCommand::BuyRelic{index},
                        _=>MerchantCommand::BuyPotion{index},
                    })
                }
                "RemoveCard" if self.run.phase==MpPhase::Shop=>{
                    // The removal service opens the deck screen (MpBeginRemoval); its Choose child
                    // indexes that screen, which lists the removal offers in order.
                    let children=&self.children[seq];
                    if children.is_empty()&&self.probing {
                        // The live advisor's BeginRemoval: the service opens its deck screen,
                        // whose pick is the next decision.
                        self.execute(seq,actor,Command::MpBeginRemoval,false)?;
                        self.finish(seq)?;continue;
                    }
                    let [child]=children[..] else{return Err(fail("FOLD_MISSING_REMOVAL_CHOICE"))};
                    let c=&self.recording.payload["actions"][child]["action"];
                    let removals:Vec<_>=self.run.native_shop_offers(actor).map_err(|_|fail("MISSING_NATIVE_SHOP"))?
                        .filter(|o|o.kind==NativeShopKind::Removal&&json!(o.price)==a["price"]).collect();
                    let command=match c["indices"].as_array().map(Vec::as_slice).unwrap_or_default() {
                        // The deck screen closed without a pick (the live advisor's CancelRemoval).
                        []=>Command::MpCancelRemoval,
                        [i]=>{
                            let card=removals.get(index(i)? as usize).and_then(|o|o.card).ok_or_else(||fail("INVALID_SELECTOR_INDEX"))?;
                            if checkpoint::card(card)?!=c["cards"][0]{return Err(fail("CARD_IDENTITY_MISMATCH"));}
                            Command::MpMerchant(MerchantCommand::RemoveCard{instance:Some(card.instance_id)})
                        }
                        _=>return Err(fail("FOLD_MULTI_SELECTOR_UNSUPPORTED")),
                    };
                    self.execute(seq,actor,Command::MpBeginRemoval,false)?;
                    self.processed[child]=true;self.finished[child]=true;
                    command
                }
                "PickCardBundle" if self.run.scroll_box_bundles[actor].is_some()=>{
                    // ScrollBoxes.cs:48-92: the owner picks one of two bundles.
                    let i=index(&a["index"])?;
                    let bundle=self.run.scroll_box_bundles[actor].as_ref().unwrap().get(i as usize)
                        .ok_or_else(||fail("INVALID_BUNDLE_INDEX"))?;
                    if Some(&bundle.iter().map(checkpoint::card).collect::<std::result::Result<Vec<_>,_>>()?)!=a["cards"].as_array(){
                        return Err(fail("BUNDLE_IDENTITY_MISMATCH"));
                    }
                    Command::MpScrollBoxBundle{index:i}
                }
                "PickPotion" if self.run.phase==MpPhase::Neow=>{
                    if self.run.neow_potion_rewards[actor].map(|p|json!(checkpoint::potion_name(p)))!=Some(a["potion_id"].clone()){
                        return Err(fail("POTION_IDENTITY_MISMATCH"));
                    }
                    self.execute(seq,actor,Command::MpSelectNeowPotion{accept:true},false)?;
                    self.ledger.select_neow(actor,"PotionReward",None)?;
                    self.finish(seq)?;continue;
                }
                "OpenReward"=>{
                    let children:Vec<_>=self.children[seq].iter().copied().filter(|&i|matches!(
                        self.recording.payload["actions"][i]["action"]["kind"].as_str(),Some("PickCard"|"Skip"|"SacrificeCardReward"))).collect();
                    if children.len()!=1{return Err(fail("FOLD_MISSING_REWARD_CHOICE"));}
                    let child=&self.recording.payload["actions"][children[0]];
                    let c=&child["action"];
                    if c["kind"]!="PickCard" {
                        // The card screen's alternatives (CardRewardAlternative.Generate): Skip
                        // closes it with the reward unselected; Pael's Wing's SACRIFICE completes it.
                        if c["kind"]=="SacrificeCardReward"&&(c["reward_type"]!="card"||c["reward_index"]!=a["reward_index"]) {
                            return Err(fail("CARD_REWARD_KIND_MISMATCH"));
                        }
                        self.execute(seq,actor,Command::MpOpenCardReward,false)?;
                        let command=if c["kind"]=="Skip" {Command::MpSkipCardScreen} else {
                            let relics=self.run.card_reward_sacrifices(actor as u64+1,actor).map_err(|_|fail("MISSING_NATIVE_REWARDS"))?;
                            let [relic]=relics[..] else{return Err(fail("ORIGINAL_INPUT_HAS_NO_EXACT_NATIVE_ACTION"))};
                            Command::MpSacrificeCardReward{relic:relic as u32}
                        };
                        self.execute(seq,actor,command,false)?;
                        self.processed[children[0]]=true;self.finished[children[0]]=true;
                        self.complete_rewards(seq,actor)?;
                        self.finish(seq)?;continue;
                    }
                    let offered=c["offered_cards"].as_array().ok_or_else(||fail("MISSING_CARD_OFFER"))?;
                    let actual=self.run.rewards.as_ref().ok_or_else(||fail("MISSING_NATIVE_REWARDS"))?[actor]
                        .cards.iter().map(checkpoint::card).collect::<std::result::Result<Vec<_>,_>>()?;
                    if actual!=*offered||c["reward_index"]!=a["reward_index"]{
                        return Err(fail("CARD_REWARD_OFFER_MISMATCH"));
                    }
                    let choice=CardRewardChoice{seq:children[0] as u32,parent_seq:seq as u32,
                        seat:index(&c["player"])? as u8,index:index(&c["index"])?,
                        offered:offered.iter().map(identity).collect::<Result<_>>()?,chosen:identity(&c["card"])?};
                    let fold=folding::fold_card_reward(seq as u32,actor as u8,Some(&choice)).map_err(from_fold)?;
                    // NRewardButton opens the card screen (CardReward.OnSelect); the pick follows.
                    self.execute(seq,actor,Command::MpOpenCardReward,false)?;
                    self.processed[children[0]]=true;self.finished[children[0]]=true;
                    fold.command
                }
                "Collect" if a["reward_type"]=="gold"=>{
                    // GoldRewards sort first in the RewardsSet (RewardsSetIndex 1).
                    let n=index(&a["reward_index"])? as usize;
                    let r=&self.run.rewards.as_ref().ok_or_else(||fail("MISSING_NATIVE_REWARDS"))?[actor];
                    if n>=r.gold.len()||r.gold_claimed(n){return Err(fail("INVALID_GOLD_COLLECTION"));}
                    Command::MpTakeGold{index:n as u32}
                }
                "PlayCard"=>{
                    let hand=index(&a["hand_index"])?;
                    let c=self.run.combat().ok_or_else(||fail("MISSING_NATIVE_COMBAT"))?;
                    let k=*c.players[actor as u8].hand.get(hand as usize).ok_or_else(||fail("INVALID_HAND_INDEX"))?;
                    if checkpoint::card(&c.cards[k as usize])?!=a["card"]{return Err(fail("CARD_IDENTITY_MISMATCH"));}
                    let target=if a["target"].is_null(){None}else{
                        Some(u16::try_from(index(&a["target"]["index"])?).map_err(|_|fail("INVALID_TARGET_INDEX"))?)
                    };
                    Command::MpPlayCard{hand,target}
                }
                "EndTurn"=>Command::MpEndTurn,
                "Choose" if self.run.combat().is_some_and(|c|c.pending_choice_for_player(actor as u8)
                    .is_some_and(|p|p.is_multi()))=>{
                    // A multi-card selector (e.g. NeowsFury.cs:36-40, 0..Cards from discard):
                    // each recorded index toggles, then the confirm.
                    let indices=a["indices"].as_array().ok_or_else(||fail("MISSING_SELECTOR_INDICES"))?;
                    for n in indices {
                        self.execute(seq,actor,Command::MpResolveCombatChoice{index:Some(index(n)?)},false)?;
                    }
                    if self.run.combat().is_some_and(|c|c.pending_choice_for_player(actor as u8).is_some_and(|p|p.is_multi())) {
                        self.execute(seq,actor,Command::MpResolveCombatChoice{index:None},false)?;
                    }
                    self.finish(seq)?;continue;
                }
                "Choose"=>{
                    let indices=a["indices"].as_array().ok_or_else(||fail("MISSING_SELECTOR_INDICES"))?;
                    if indices.len()>1{return Err(fail("FOLD_MULTI_SELECTOR_UNSUPPORTED"));}
                    let choice=indices.first().map(index).transpose()?;
                    if let Some(cards)=self.run.neow_cards[actor].as_deref() {
                        // A Neow relic's skippable choose-a-card screen (MassiveScroll.cs:24-45).
                        if let Some(i)=choice {
                            let card=cards.get(i as usize).ok_or_else(||fail("INVALID_SELECTOR_INDEX"))?;
                            if checkpoint::card(card)?!=a["cards"][0]{return Err(fail("CARD_IDENTITY_MISMATCH"));}
                        }
                        Command::MpSelectNeowCard{index:choice}
                    }else{Command::MpResolveCombatChoice{index:choice}}
                }
                "Move" if a["sync_kind"]=="map_vote"=>{
                    // The room's proceed button only opens this seat's map (NRestSiteRoom /
                    // NMerchantRoom); the recorder writes the vote, not the click.
                    if self.run.phase==MpPhase::RestSite&&self.run.native_rest_proceed_available(actor) {
                        self.execute(seq,actor,Command::MpSkipRest,false)?;
                    }else if self.run.phase==MpPhase::Shop&&!self.run.native_shop_proceeded(actor) {
                        self.execute(seq,actor,Command::MpLeaveShop,false)?;
                    }
                    Command::MpMove{
                    x:i32::try_from(a["coord"][0].as_i64().ok_or_else(||fail("INVALID_MAP_COORD"))?)
                        .map_err(|_|fail("INVALID_MAP_COORD"))?,
                    y:i32::try_from(a["coord"][1].as_i64().ok_or_else(||fail("INVALID_MAP_COORD"))?)
                        .map_err(|_|fail("INVALID_MAP_COORD"))?,
                }},
                _=>return Err(fail("ORIGINAL_INPUT_FOLD_UNSUPPORTED")),
            };
            self.execute(seq,actor,command,false)?;
            if matches!(command,Command::MpTakeCard{..}|Command::MpTakeGold{..}|Command::MpTakeSpecialCard{..}) {
                self.complete_rewards(seq,actor)?;
            }
            if command==Command::MpEndTurn {
                for seat in 0..self.recording.party.len() {
                    if self.run.combat().is_some_and(|c|c.needs_enemy_turn_acknowledgement(seat as u8)) {
                        self.execute(seq,seat,Command::MpReadyForEnemyTurn,true)?;
                    }
                }
            }
            self.finish(seq)?;
        }
        self.inputs_done=true;
        if self.live {return Ok(());}
        if self.finished.iter().any(|done|!*done){return Err(fail("UNCONSUMED_ORIGINAL_INPUT"));}
        if self.floors!=self.recording.payload["floor_digests"].as_array().unwrap().len() {
            return Err(fail("UNCONSUMED_FLOOR_CERTIFICATE"));
        }
        let state=checkpoint::project_state(&view(&self.run,&self.closed,self.local)?,
            &self.ledger.values,self.local)?;
        checkpoint::compare(&state,&self.recording.payload["result"]["terminal_state"])?;
        self.boundaries+=1;
        // A capture that stops with the party alive (a6cc282c mp-merchant ends in the shop) is
        // certified up to its last state, but it is not a natural terminal.
        if self.run.phase!=MpPhase::RunOver {return Err(fail("RECORDING_ENDS_BEFORE_RUN_OVER"));}
        if self.recording.payload["result"]["won"]!=false {return Err(fail("NATIVE_TERMINAL_DIVERGENCE"));}
        Ok(())
    }
}
/// Drives every original input; the replay (when one started) keeps the native plan
/// reproduced before the first divergence.
fn drive_all(recording:&Recording)->(Option<Replay<'_>>,Result<()>) {
    if crate::recording::validate_parents(&recording.payload).is_err() {
        return (None,Err(fail("INVALID_PARENT_SEQUENCE")));
    }
    if let Err(e)=crate::state_hash::validate(recording){return (None,Err(e.into()));}
    let mut replay=match Replay::new(recording){Ok(replay)=>replay,Err(e)=>return (None,Err(e))};
    let initialized=replay.run.initialization_checkpoint_view(replay.local)
        .map_err(|_|fail("INITIALIZATION_VIEW_UNAVAILABLE"))
        .and_then(|view|crate::certification::initialization(recording,&view).map_err(Into::into));
    if let Err(e)=initialized {return (None,Err(e));}
    let result=replay.drive().map_err(|mut e|{if e.seq.is_none(){e.seq=Some(replay.current_seq);}e});
    (Some(replay),result)
}
pub fn verify(recording:&Recording)->Result<VerifiedParty<'_>> {
    require_training_ascension(recording)?;
    let (replay,result)=drive_all(recording);
    result?;
    let replay=replay.expect("a fully driven recording has a replay");
    Ok(VerifiedParty{recording,steps:replay.steps,ops:replay.ops,boundaries:replay.boundaries,floors:replay.floors})
}
pub(crate) fn reproduce(recording:&Recording)->crate::Reproduction {
    let (replay,result)=drive_all(recording);
    let (steps,ops,inputs_done)=replay.map_or((Vec::new(),Vec::new(),false),|r|(r.steps,r.ops,r.inputs_done));
    crate::Reproduction{steps,ops,inputs_done,failure:result.err()}
}

/// A live replay between requests: everything but the recording it reads and its scratch.
#[derive(Clone)]
pub(crate) struct Live{run:MpRun,decision:DecisionId,closed:Option<Box<Combat>>,ledger:Ledger,steps:Vec<ReplayStep>,
    ops:Vec<Op>,processed:Vec<bool>,finished:Vec<bool>,children:Vec<Vec<usize>>,boundaries:usize,local:usize,
    current_seq:usize,floors:usize}
impl Live {
    pub(crate) fn run_mut(&mut self)->&mut MpRun {&mut self.run}
    /// The checkpoint a recorder writes for this state, with its reward ledger.
    #[cfg(test)]
    pub(crate) fn checkpoint(&self)->Value {
        checkpoint::project(&view(&self.run,&self.closed,self.local).unwrap(),&self.ledger.values,self.local).unwrap()
    }
    #[cfg(test)]
    pub(crate) fn rewards(&self)->&[Value] {&self.ledger.values}
    #[cfg(test)]
    pub(crate) fn steps(&self)->&[ReplayStep] {&self.steps}
    /// Stages a SpecialCardReward (a Thieving Hopper's returned card) in `seat`'s open rewards
    /// set, at its RewardsSetIndex place in the set and in the seat's latest ledger group;
    /// returns its set position.
    #[cfg(test)]
    pub(crate) fn add_special_card_reward(&mut self,seat:usize,id:sts2_sim::tables::CardId)->usize {
        self.run.roster.next_card_id+=1;
        let mut card=sts2_sim::card::Card::from_factory(id,false,self.run.roster.next_card_id).unwrap();
        card.owner=seat as u8;
        let entry=json!({"kind":"SpecialCardReward","selected":false,"cards":[checkpoint::card(&card).unwrap()]});
        let r=&mut self.run.rewards.as_mut().unwrap()[seat];
        r.special_cards.push(Some(card));
        let at=r.special_card_reward_index(r.special_cards.len()-1).unwrap();
        let g=self.ledger.groups.iter_mut().rev().find(|g|g.actor==seat&&!g.pending).unwrap();
        self.ledger.values.insert(g.start+at,entry);g.end+=1;
        at
    }
}
impl<'a> Replay<'a> {
    /// Continues `live` over `recording`: the inputs it processed, possibly followed by new ones.
    fn resume(recording:&'a Recording,live:Live,encoder:Box<NativeEncoder>)->Self{
        let Live{run,decision,closed,ledger,steps,ops,mut processed,mut finished,mut children,boundaries,local,
            current_seq,floors}=live;
        let rows=recording.payload["actions"].as_array().unwrap();
        for (i,row) in rows.iter().enumerate().skip(processed.len()) {
            children.push(Vec::new());
            if let Some(parent)=row["parent_seq"].as_u64(){children[parent as usize].push(i);}
        }
        processed.resize(rows.len(),false);finished.resize(rows.len(),false);
        Self{live:true,probing:false,recording,run,encoder,obs:Box::new(NativeObsV1::new()),decision,closed,ledger,steps,ops,
            processed,finished,children,boundaries,local,current_seq,floors,inputs_done:false}
    }
    fn suspend(self)->(Live,Box<NativeEncoder>){
        let Self{run,decision,closed,ledger,steps,ops,processed,finished,children,boundaries,local,current_seq,
            floors,encoder,..}=self;
        (Live{run,decision,closed,ledger,steps,ops,processed,finished,children,boundaries,local,current_seq,floors},encoder)
    }
}

/// The run before its first input.
#[inline(never)]
pub(crate) fn live_start(recording:&Recording)->Result<Live>{
    let replay=Replay::new(recording)?;
    crate::certification::initialization(recording,&replay.run.initialization_checkpoint_view(replay.local)
        .map_err(|_|fail("INITIALIZATION_VIEW_UNAVAILABLE"))?)?;
    Ok(replay.suspend().0)
}

/// Drives `live` through the inputs it has not processed yet. Incomplete (`false`) where a
/// reward was opened whose card choice has not arrived: the state stops at that input.
#[inline(never)]
pub(crate) fn live_drive(recording:&Recording,live:Live,encoder:Box<NativeEncoder>)->Result<(Live,Box<NativeEncoder>,bool)>{
    let mut replay=Replay::resume(recording,live,encoder);
    let complete=match replay.drive() {
        Ok(())=>true,
        // Opening a multiplayer reward or removal screen precedes its nested card confirmation.
        // No native action has been dispatched by either branch yet.
        Err(error) if matches!(error.code,"FOLD_MISSING_REWARD_CHOICE"|"FOLD_MISSING_REMOVAL_CHOICE")=>false,
        Err(mut error)=>{
            if error.seq.is_none(){error.seq=Some(replay.current_seq);}
            return Err(error);
        },
    };
    let (live,encoder)=replay.suspend();
    Ok((live,encoder,complete))
}

/// The native steps a live input appended to the inputs `live` processed adds.
#[inline(never)]
pub(crate) fn live_probe(recording:&Recording,live:&Live,encoder:Box<NativeEncoder>)->Result<Vec<ReplayStep>>{
    let count=live.steps.len();
    let mut replay=Replay::resume(recording,live.clone(),encoder);
    replay.probing=true;
    replay.drive().map_err(|mut e|{if e.seq.is_none(){e.seq=Some(replay.current_seq);}e})?;
    Ok(replay.steps.split_off(count))
}

/// Every seat's decision after `prefix`, native steps taken from `live`'s own decision (a live
/// option's leading clicks the recorder writes no row for, `LiveMirror::pending_after`: a seat's
/// chest open before its treasure vote, a reward or removal screen's open before its pick).
#[inline(never)]
pub(crate) fn live_pending(recording:&Recording,live:&Live,encoder:Box<NativeEncoder>,prefix:&[ReplayStep])
    ->Result<(Vec<crate::live::Pending>,crate::live::LiveRun)>{
    let mut replay=Replay::resume(recording,live.clone(),encoder);
    replay.advance()?;
    for step in prefix {
        let decision=DecisionId{actor:step.actor,..replay.decision};
        let net=step.actor as u64+1;
        replay.encoder.encode_multiplayer(&replay.run,decision,net,&mut replay.obs)
            .map_err(|_|fail("NATIVE_OBSERVATION_FAILED"))?;
        let legal={
            let v=replay.obs.view().map_err(|_|fail("NATIVE_OBSERVATION_FAILED"))?;
            v.status==DecisionStatus::Actionable&&step.candidate_slot<v.candidate_len
                &&v.candidates.sampleable(step.candidate_slot,v.candidate_len)
        }&&replay.obs.binding(step.candidate_slot,decision,net).is_ok_and(|b|b.command==step.command);
        if !legal {return Err(fail("LIVE_OPTION_NOT_LEGAL"));}
        replay.decision=decision;
        replay.encoder.dispatch_multiplayer(&mut replay.run,&mut replay.decision,net,&mut replay.obs,step.candidate_slot)
            .map_err(|_|fail("NATIVE_ACTION_REJECTED"))?;
    }
    let mut pending=Vec::new();
    for actor in 0..recording.party.len() {
        let decision=DecisionId{actor:actor as u8,..replay.decision};
        let mut obs=Box::new(NativeObsV1::new());
        replay.encoder.encode_multiplayer(&replay.run,decision,actor as u64+1,&mut obs)
            .map_err(|_|fail("NATIVE_OBSERVATION_FAILED"))?;
        pending.push(crate::live::Pending::new(obs,decision,actor as u64+1)?);
    }
    Ok((pending,crate::live::LiveRun::Party(replay.run)))
}
