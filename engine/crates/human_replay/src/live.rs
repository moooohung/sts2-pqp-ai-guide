//! Live prefixes use the original replay folders, never a second action translator.
//! Prefix reconstruction also handles parents whose nested choices arrive later.
use serde_json::Value;
use sts2_native_obs::*;
use crate::{party::{Failure,fail},recording::Recording};

pub struct Pending {
    pub observation:Box<NativeObsV1>,
    pub decision:DecisionId,
    pub legal:Vec<(usize,Binding)>,
}
impl Pending {
    pub(crate) fn new(observation:Box<NativeObsV1>,decision:DecisionId,net:u64)->Result<Self,Failure>{
        let view=observation.view().map_err(|_|fail("NATIVE_OBSERVATION_FAILED"))?;
        let mut legal=Vec::new();
        if view.status==DecisionStatus::GameplayFault {return Err(fail("NATIVE_GAMEPLAY_FAULT"));}
        if view.status==DecisionStatus::Actionable {
            for slot in 0..view.candidate_len {
                if view.candidates.sampleable(slot,view.candidate_len) {
                    legal.push((slot,observation.binding(slot,decision,net)
                        .map_err(|_|fail("NATIVE_BINDING_FAILED"))?));
                }
            }
        }
        Ok(Self{observation,decision,legal})
    }
}

pub enum LiveRun { Solo(sts2_sim::run::RunManager), Party(sts2_sim::run::mp::MpRun) }
#[doc(hidden)]
pub enum RunMut<'a> { Solo(&'a mut sts2_sim::run::RunManager), Party(&'a mut sts2_sim::run::mp::MpRun) }

/// Faults injected into an advanced replay, never a fresh one, so that tests can check
/// callers answer from a fresh replay instead.
#[doc(hidden)]
#[derive(Clone,Copy,Default)]
pub struct AdvancedFault {
    /// Changes the advanced replay's run once it is driven through the consumed inputs.
    pub run:Option<fn(RunMut<'_>)>,
    /// Applied to the native steps of each option probe.
    pub probe:Option<fn(&mut Vec<crate::party::ReplayStep>)->Result<(),Failure>>,
}

/// A replay's state between requests, without the recording it reads. Boxed, with its
/// encoder, so that requests keep to a default 2 MiB thread stack.
#[derive(Clone)]
enum Live {Solo(Box<crate::solo::Live>),Party(Box<crate::party::Live>)}
impl Live {
    fn start(recording:&Recording)->Result<Self,Failure>{
        Ok(if recording.party.len()==1 {Self::Solo(Box::new(crate::solo::live_start(recording)?))}
            else {Self::Party(Box::new(crate::party::live_start(recording)?))})
    }
    fn drive(self,recording:&Recording,encoder:Box<NativeEncoder>)->Result<(Self,Box<NativeEncoder>,bool),Failure>{
        Ok(match self {
            Self::Solo(live)=>{let (live,encoder,complete)=crate::solo::live_drive(recording,*live,encoder)?;(Self::Solo(Box::new(live)),encoder,complete)},
            Self::Party(live)=>{let (live,encoder,complete)=crate::party::live_drive(recording,*live,encoder)?;(Self::Party(Box::new(live)),encoder,complete)},
        })
    }
    /// The decision after `prefix`, a live option's leading native steps.
    fn pending(&self,recording:&Recording,encoder:Box<NativeEncoder>,prefix:&[crate::party::ReplayStep])
        ->Result<(Vec<Pending>,LiveRun),Failure>{
        match self {
            Self::Solo(live)=>crate::solo::live_pending(live,encoder,prefix),
            Self::Party(live)=>crate::party::live_pending(recording,live,encoder,prefix),
        }
    }
    fn probe(&self,recording:&Recording,encoder:Box<NativeEncoder>)->Result<Vec<crate::party::ReplayStep>,Failure>{
        match self {
            Self::Solo(live)=>crate::solo::live_probe(recording,live,encoder),
            Self::Party(live)=>crate::party::live_probe(recording,live,encoder),
        }
    }
    fn run_mut(&mut self)->RunMut<'_>{
        match self {Self::Solo(live)=>RunMut::Solo(live.game_mut()),Self::Party(live)=>RunMut::Party(live.run_mut())}
    }
}

fn rows(recording:&mut Recording)->&mut Vec<Value>{recording.payload["actions"].as_array_mut().unwrap()}
fn check_input(recording:&Recording,seq:usize)->Result<(),Failure>{
    let row=&recording.payload["actions"][seq];
    if seq>=100_000 || row["seq"].as_u64()!=Some(seq as u64)
        || row["action"]["player"].as_u64().is_none_or(|s|s>=recording.party.len() as u64)
        || row["action"]["kind"].as_str().is_none()
        || !crate::recording::action_in_schema(&recording.payload["action_schema"],&row["action"])
        || !row["before"].is_object()
        || (!row["parent_seq"].is_null() && row["parent_seq"].as_u64().is_none_or(|s|s>=seq as u64)) {
        return Err(Failure{code:"INVALID_ORIGINAL_INPUT",seq:Some(seq),path:String::new()});
    }
    Ok(())
}

/// Worker-owned original-input journal. No final result or floor digests required.
/// `pending` reconstructs the prefix through the shared replay implementation;
/// a refused prefix never yields observations from the last successful state.
/// One replay is kept and only driven through newly consumed inputs, so a request costs
/// about the same at any point of a run. An advanced replay (`!fresh()`) can be wrong where a
/// fresh one is not: a caller whose request fails or panics on it, or finds it disagreeing,
/// calls `restart` and answers the whole request again from a fresh replay.
pub struct LiveMirror {
    recording:Recording,
    // Consumed inputs; the recording holds no others between calls.
    consumed:usize,
    // The replay through the consumed inputs, and its encoder.
    committed:Option<(Live,Box<NativeEncoder>)>,
    // Where pending decisions and option checks start when that is not `committed`: a party
    // replay stops at a reward whose card choice has not arrived, and is driven again from
    // before that reward once it has.
    ahead:Option<Live>,
    // `committed` (and `ahead`) cover every consumed input.
    synced:bool,
    // The replay last driven was replayed from the run start, not advanced.
    fresh:bool,
    #[doc(hidden)]
    pub fault:AdvancedFault,
}
impl LiveMirror {
    pub fn new(run_start:&[u8])->Result<Self,Failure>{
        let mut recording=crate::recording::load_run_start(run_start)
            .map_err(|_|fail("INVALID_RUN_START"))?;
        let consumed=rows(&mut recording).len();
        Ok(Self{recording,consumed,committed:None,ahead:None,synced:false,fresh:true,fault:AdvancedFault::default()})
    }
    pub fn consume(&mut self,row:Value)->Result<(),Failure>{
        let seq=rows(&mut self.recording).len();
        rows(&mut self.recording).push(row);
        if let Err(error)=check_input(&self.recording,seq) {
            rows(&mut self.recording).pop();
            return Err(error);
        }
        self.consumed+=1;
        self.synced=false;
        Ok(())
    }
    /// Whether answers at the consumed inputs come from a replay from the run start
    /// rather than an advanced one (also while that replay is being driven).
    pub fn fresh(&self)->bool {self.fresh}
    /// Drops the replay, also one a panic left mid-call: the next answer replays from the run start.
    pub fn restart(&mut self){
        let consumed=self.consumed;
        rows(&mut self.recording).truncate(consumed);
        self.committed=None;self.ahead=None;self.synced=false;self.fresh=true;
    }
    fn sync(&mut self,encoder:&dyn Fn()->NativeEncoder)->Result<(),Failure>{
        if self.synced {return Ok(());}
        self.ahead=None;
        let (live,scratch)=match self.committed.take() {
            Some(committed)=>{self.fresh=false;committed},
            None=>{self.fresh=true;(Live::start(&self.recording)?,Box::new(encoder()))},
        };
        let rollback=matches!(live,Live::Party(_)).then(||live.clone());
        let (mut live,scratch,complete)=live.drive(&self.recording,scratch)?;
        if !self.fresh && let Some(fault)=self.fault.run {fault(live.run_mut());}
        if complete {self.committed=Some((live,scratch));}
        else {self.committed=Some((rollback.unwrap(),scratch));self.ahead=Some(live);}
        self.synced=true;
        Ok(())
    }
    /// `op` on the replay at the consumed inputs.
    fn at_inputs<T>(&mut self,encoder:&dyn Fn()->NativeEncoder,
        op:impl FnOnce(&mut Recording,&Live)->Result<T,Failure>)->Result<T,Failure>{
        self.sync(encoder)?;
        let live=self.ahead.as_ref().unwrap_or_else(||&self.committed.as_ref().unwrap().0);
        op(&mut self.recording,live)
    }
    pub fn pending(&mut self,encoder:impl Fn()->NativeEncoder)->Result<Vec<Pending>,Failure>{
        self.pending_with_run(encoder).map(|(pending,_)|pending)
    }
    /// Also returns the replayed run itself (party seat `i` has network id `i + 1`).
    /// It holds the simulator's hidden future: callers must not show or use it
    /// except through a determinization that re-samples that future.
    pub fn pending_with_run(&mut self,encoder:impl Fn()->NativeEncoder)->Result<(Vec<Pending>,LiveRun),Failure>{
        self.at_inputs(&encoder,|recording,live|live.pending(recording,Box::new(encoder()),&[]))
    }
    /// The decision reached from the published one by `prefix`, the leading native steps
    /// that every option of a live decision shares (`resolve_sequences`).
    pub fn pending_after(&mut self,prefix:&[crate::party::ReplayStep],encoder:impl Fn()->NativeEncoder)->Result<Vec<Pending>,Failure>{
        self.at_inputs(&encoder,|recording,live|live.pending(recording,Box::new(encoder()),prefix)).map(|(p,_)|p)
    }

    /// Resolve an independently captured live action through the very same
    /// original-input folder as an actual confirmation. Never changes the consumed inputs.
    pub fn resolve(&mut self,action:Value,before:&Value,parent:Option<usize>,
        encoder:impl Fn()->NativeEncoder)->Result<crate::party::ReplayStep,Failure>{
        self.resolve_many(&[action],before,parent,encoder)?.into_iter().next()
            .ok_or_else(||fail("LIVE_OPTION_HAS_NO_NATIVE_ACTION"))
    }

    /// One native step per live action.
    pub fn resolve_many(&mut self,actions:&[Value],before:&Value,parent:Option<usize>,
        encoder:impl Fn()->NativeEncoder)->Result<Vec<crate::party::ReplayStep>,Failure>{
        self.resolve_sequences(actions,before,parent,encoder)?.into_iter().map(|steps|{
            let mut steps=steps.into_iter();
            let chosen=steps.next().ok_or_else(||fail("LIVE_OPTION_HAS_NO_NATIVE_ACTION"))?;
            if steps.next().is_some(){return Err(fail("LIVE_OPTION_HAS_MULTIPLE_NATIVE_ACTIONS"));}
            Ok(chosen)
        }).collect()
    }

    /// The native steps each live action takes from the published decision, in order:
    /// one step, or leading clicks the recorder writes no row for and the advisor does not
    /// publish (the solo treasure relic choice offered on room entry needs the chest
    /// button first, AdvisorDecisions.cs:137-139, NTreasureRoom.cs:203-245; a party seat's
    /// treasure vote its own chest open, a party card or removal pick its screen's open).
    /// Each action is driven as the next input from a copy of the replay at the consumed inputs.
    pub fn resolve_sequences(&mut self,actions:&[Value],before:&Value,parent:Option<usize>,
        encoder:impl Fn()->NativeEncoder)->Result<Vec<Vec<crate::party::ReplayStep>>,Failure>{
        let seq=rows(&mut self.recording).len();
        let input=serde_json::json!({"seq":seq,"action":null,"before":before,"parent_seq":parent});
        rows(&mut self.recording).push(input.clone());
        let checked=actions.iter().try_for_each(|action|{
            rows(&mut self.recording)[seq]["action"]=action.clone();
            check_input(&self.recording,seq)
        });
        rows(&mut self.recording).pop();
        checked?;
        self.sync(&encoder)?;
        let fault=if self.fresh {None} else {self.fault.probe};
        let results=self.at_inputs(&encoder,|recording,live|{
            rows(recording).push(input);
            let results=actions.iter().map(|action|{
                rows(recording)[seq]["action"]=action.clone();
                let mut steps=live.probe(recording,Box::new(encoder()))?;
                if let Some(fault)=fault {fault(&mut steps)?;}
                Ok(steps)
            }).collect::<Result<Vec<_>,_>>();
            rows(recording).pop();
            results
        })?;
        results.into_iter().map(|steps|{
            let added:Vec<_>=steps.into_iter().filter(|s|!s.forced).collect();
            if added.is_empty(){return Err(fail("LIVE_OPTION_HAS_NO_NATIVE_ACTION"));}
            Ok(added)
        }).collect()
    }
}

