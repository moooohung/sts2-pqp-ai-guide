//! Bounded, duplicate-key rejecting recording reader. Reading is not replay
//! certification: v1 remains inspectable but must never enter training.
use serde::de::{self, DeserializeSeed, MapAccess, SeqAccess, Visitor};
use serde_json::Value;
use sts2_sim::run::mp::Character;
use crate::Reason;
use std::io::Read;

#[derive(Clone)]
pub struct Recording {
    pub payload: Value,
    pub numeric_seed: Option<u64>,
    pub party: Vec<Character>,
    /// RunManager.IsSingleplayerOrFakeMultiplayer. The payload's `mode:"multiplayer"` does not
    /// distinguish it: set from the harness's `harness_transport` field, or by the loader of an
    /// older capture whose harness log discloses fake transport.
    pub fake_multiplayer: bool,
}
impl Recording {
    pub fn is_v2(&self) -> bool { self.payload["schema"] == "sts2-human-run-v2" }
    /// Marks a party capture made by the original-DLL fake multiplayer transport, whose
    /// TreasureRoomRelicSynchronizer.BeginRelicPicking pre-votes for every non-local seat.
    pub fn with_fake_multiplayer(mut self) -> Self { self.fake_multiplayer = true; self }
}

struct Bounded<'a> { depth: usize, tokens: &'a mut usize }
impl<'de> DeserializeSeed<'de> for Bounded<'_> {
    type Value = Value;
    fn deserialize<D: de::Deserializer<'de>>(self, d: D) -> Result<Value,D::Error> {
        if self.depth > 48 || *self.tokens == 0 { return Err(de::Error::custom("JSON budget")); }
        *self.tokens -= 1;
        d.deserialize_any(self)
    }
}
impl<'de> Visitor<'de> for Bounded<'_> {
    type Value = Value;
    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str("bounded JSON") }
    fn visit_bool<E: de::Error>(self, x: bool) -> Result<Value,E> { Ok(x.into()) }
    fn visit_i64<E: de::Error>(self, x: i64) -> Result<Value,E> { Ok(x.into()) }
    fn visit_u64<E: de::Error>(self, x: u64) -> Result<Value,E> { Ok(x.into()) }
    fn visit_f64<E: de::Error>(self, x: f64) -> Result<Value,E> {
        serde_json::Number::from_f64(x).map(Value::Number).ok_or_else(|| E::custom("nonfinite"))
    }
    fn visit_unit<E: de::Error>(self) -> Result<Value,E> { Ok(Value::Null) }
    fn visit_str<E: de::Error>(self, x: &str) -> Result<Value,E> {
        if x.len() > 8192 { return Err(E::custom("string budget")); } Ok(x.into())
    }
    fn visit_string<E: de::Error>(self, x: String) -> Result<Value,E> { self.visit_str(&x) }
    fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Value,A::Error> {
        let mut out = Vec::new();
        while let Some(x) = a.next_element_seed(Bounded { depth:self.depth+1,tokens:self.tokens })? {
            if out.len() >= 100_000 { return Err(de::Error::custom("array budget")); }
            out.push(x);
        }
        Ok(Value::Array(out))
    }
    fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Value,A::Error> {
        let mut out = serde_json::Map::new();
        while let Some(key) = a.next_key::<String>()? {
            if key.len()>256 || out.len()>=1024 || out.contains_key(&key) {
                return Err(de::Error::custom("duplicate key/object budget"));
            }
            let x = a.next_value_seed(Bounded { depth:self.depth+1,tokens:self.tokens })?;
            out.insert(key,x);
        }
        Ok(Value::Object(out))
    }
}

/// A player upload: the production cap, and never a harness capture.
pub fn load(bytes: &[u8]) -> Result<Recording,Reason> {
    load_bytes(bytes, UPLOAD, Source::Upload)
}

fn load_bytes(bytes: &[u8], limits:(usize,usize), source: Source) -> Result<Recording,Reason> {
    let cap=limits.0;
    if bytes.starts_with(&[0x1f,0x8b]) {
        if bytes.len()>cap+65536 { return Err(Reason::InvalidRecording); }
        let mut gzip=flate2::bufread::GzDecoder::new(bytes);
        let mut raw=Vec::new();
        gzip.by_ref().take(cap as u64+1).read_to_end(&mut raw)
            .map_err(|_|Reason::InvalidRecording)?;
        if raw.len()>cap || !gzip.into_inner().is_empty() {
            return Err(Reason::InvalidRecording);
        }
        return load_json_mode(&raw, false, limits, source);
    }
    load_json_mode(bytes, false, limits, source)
}

/// Missing nullable properties are the writer's omitted null representation.
/// A present non-null value must be an unsigned integer identifying an earlier
/// input; malformed values must never become "no parent" during traversal.
pub(crate) fn validate_parents(payload:&Value)->Result<(),Reason>{
    let actions=payload["actions"].as_array().ok_or(Reason::InvalidRecording)?;
    for (seq,row) in actions.iter().enumerate(){
        let parent=&row["parent_seq"];
        if !parent.is_null()&&parent.as_u64().is_none_or(|p|p>=seq as u64){
            return Err(Reason::InvalidRecording);
        }
    }
    Ok(())
}

/// `sts2-native-input-v2` adds two inputs v1 recordings never carry: the solo chest button
/// as its own `OpenChest` row, and the solo treasure Skip, a `SkipRelic` without a reward
/// index (HumanPlayRecorder Recording.cs Validate).
pub(crate) fn action_in_schema(action_schema:&Value,action:&Value)->bool {
    action_schema=="sts2-native-input-v2" ||
        !(action["kind"]=="OpenChest" || (action["kind"]=="SkipRelic" && action["reward_index"].is_null()))
}

/// The production upload cap (HumanPlayRecorder README: 16 MiB decompressed, 2M tokens).
const UPLOAD:(usize,usize)=(16*1024*1024,2_000_000);
/// Retained original-DLL evidence quarantined by the upload cap (HumanPlayRecorder README:
/// the 23,242,743-byte four-player `full-run-mp4` payload). Offline replay only; uploads
/// keep `load`'s cap.
const EVIDENCE:(usize,usize)=(64*1024*1024,8_000_000);

/// Who supplied the bytes. Only retained original-DLL evidence and the local game's own run
/// start may carry the `harness_transport` disclosure: a player must never switch upload
/// verification into fake multiplayer (its non-local treasure votes) through the payload.
#[derive(Clone,Copy,PartialEq)]
enum Source { Upload, Evidence, LiveStart }

/// Offline original-DLL evidence (JSON or gzip) under the offline cap, with every other
/// check of `load`; the only loader that honours `harness_transport`.
pub fn load_evidence(bytes: &[u8]) -> Result<Recording,Reason> {
    load_bytes(bytes, EVIDENCE, Source::Evidence)
}

/// Run-start envelope, before any original input or terminal certificate exists.
/// This is deliberately separate from completed-recording admission. The live mirror reads
/// the run start of the game it advises, which must say when that game runs a party as
/// RunManager.IsSingleplayerOrFakeMultiplayer: TreasureRoomRelicSynchronizer.BeginRelicPicking
/// then draws every non-local seat's vote from TreasureRoomRelics, and those votes are never inputs.
pub fn load_run_start(bytes: &[u8]) -> Result<Recording,Reason> {
    load_json_mode(bytes, true, UPLOAD, Source::LiveStart)
}

fn load_json_mode(bytes: &[u8], start: bool, (cap,mut tokens):(usize,usize), source: Source) -> Result<Recording,Reason> {
    let invalid = || Reason::InvalidRecording;
    if bytes.len()>cap { return Err(invalid()); }
    let mut d = serde_json::Deserializer::from_slice(bytes);
    let payload = Bounded {depth:0,tokens:&mut tokens}.deserialize(&mut d).map_err(|_|invalid())?;
    d.end().map_err(|_|invalid())?;
    if
        // The simulator reproduces original DLL 0.114.0 (ddceb879), whose recordings are
        // admitted since its oracle re-recorded the replay fixtures. 0.113.1 (62ecbe91) and 0.113.0
        // (a6cc282c) recordings stay admitted under their own labels; a play whose 0.114.0 content
        // differs diverges at that play's checkpoint and is refused there. 0861bfa1
        // (0.111) recordings predate the simulator's streams (NonCombatGeneration) and
        // child-seeded shuffles, so they need re-recording.
        !sts2_sim::game_builds::accepts_recording(
            payload["game_dll_sha256"].as_str().unwrap_or(""),
            payload["schema"].as_str().unwrap_or(""),
            payload["action_schema"].as_str().unwrap_or("")) {
        return Err(invalid());
    }
    // The shipped recorder never writes it (HumanPlayRecorder README, mod 1d556dc).
    if source==Source::Upload && payload.get("harness_transport").is_some() {
        return Err(invalid());
    }
    if payload["schema"]=="sts2-human-run-v1" {
        if start { return Err(invalid()); }
        return Ok(Recording {payload,numeric_seed:None,party:Vec::new(),fake_multiplayer:false});
    }
    let numeric_seed = payload["input_seed"].as_str().ok_or_else(invalid)?
        .parse::<u64>().map_err(|_|invalid())?;
    if payload["seed"]!=payload["input_seed"] { return Err(invalid()); }
    let roster = payload["party"].as_array().ok_or_else(invalid)?;
    if !(1..=4).contains(&roster.len()) || payload["party_size"].as_u64()!=Some(roster.len() as u64) {
        return Err(invalid());
    }
    let mut party=Vec::new();
    for (seat,p) in roster.iter().enumerate() {
        if p["seat"].as_u64()!=Some(seat as u64) { return Err(invalid()); }
        if !sts2_sim::game_builds::accepts_character(
            payload["game_dll_sha256"].as_str().unwrap_or(""),
            p["character"].as_str().unwrap_or("")) { return Err(invalid()); }
        party.push(match p["character"].as_str() {
            Some("IRONCLAD")=>Character::Ironclad,Some("SILENT")=>Character::Silent,
            Some("DEFECT")=>Character::Defect,Some("REGENT")=>Character::Regent,
            Some("NECROBINDER")=>Character::Necrobinder,Some("FOOL")=>Character::Fool,_=>return Err(invalid()),
        });
    }
    // HumanPlayRecorder README (mod 1d556dc): the harness prepends this only for a party of two
    // or more it drove as IsSingleplayerOrFakeMultiplayer. Never an upload (checked above).
    let fake_multiplayer=match payload.get("harness_transport") {
        None=>false,
        Some(t) if t=="fake_multiplayer"&&party.len()>1=>true,
        Some(_)=>return Err(invalid()),
    };
    if start {
        if !payload["initial_state"]["replay"].is_object() || !payload["setup"].is_object()
            || payload["ascension"].as_u64().is_none_or(|a|a>10)
            || payload["local_seat"].as_u64().is_none_or(|s|s>=party.len() as u64)
            || (!payload["actions"].is_null() && payload["actions"].as_array().is_none_or(|a|!a.is_empty())) {
            return Err(invalid());
        }
        let mut payload=payload;
        payload["actions"]=Value::Array(Vec::new());
        return Ok(Recording {payload,numeric_seed:Some(numeric_seed),party,fake_multiplayer});
    }
    let actions=payload["actions"].as_array().ok_or_else(invalid)?;
    if actions.is_empty() || actions.len()>100_000 ||
        !payload["initial_state"]["replay"].is_object() ||
        !payload["result"]["terminal_state"]["replay"].is_object() ||
        !payload["setup"].is_object() { return Err(invalid()); }
    validate_parents(&payload)?;
    for (seq,row) in actions.iter().enumerate() {
        if row["seq"].as_u64()!=Some(seq as u64) ||
            row["action"]["player"].as_u64().is_none_or(|s|s>=party.len() as u64) ||
            row["action"]["kind"].as_str().is_none() ||
            !action_in_schema(&payload["action_schema"],&row["action"]) ||
            (!row["after"]["replay"].is_object() && !row["before"].is_object()) {
            return Err(invalid());
        }
        let action=&row["action"];
        if action["kind"]=="PickCard" && action["reward_type"]=="card" {
            let offered=action["offered_cards"].as_array().ok_or_else(invalid)?;
            let index=action["index"].as_u64().ok_or_else(invalid)?;
            if offered.get(usize::try_from(index).map_err(|_|invalid())?)!=Some(&action["card"]) {
                return Err(invalid());
            }
        }
    }
    let floors=payload["floor_digests"].as_array().ok_or_else(invalid)?;
    // Training admission (A10 only) is enforced by verify, not by this reader.
    if floors.is_empty() || floors.len()>1000 || payload["ascension"].as_u64().is_none_or(|a|a>10) ||
        payload["local_seat"].as_u64().is_none_or(|s|s>=party.len() as u64) {
        return Err(invalid());
    }
    Ok(Recording {payload,numeric_seed:Some(numeric_seed),party,fake_multiplayer})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn malformed_and_duplicate_json_are_rejected_before_replay() {
        for bytes in [b"{}".as_slice(),b"{\"schema\":\"sts2-human-run-v2\"}",
            b"{\"x\":0,\"x\":1}",b"{}{}",b"\xff"] {
            assert!(matches!(load(bytes),Err(Reason::InvalidRecording)));
        }
        assert!(load(format!("{}0{}","[".repeat(50),"]".repeat(50)).as_bytes()).is_err());
    }
    #[test]
    fn gzip_members_tails_and_bombs_are_rejected() {
        use std::io::Write;
        let compress=|raw:&[u8]| {
            let mut e=flate2::write::GzEncoder::new(Vec::new(),flate2::Compression::fast());
            e.write_all(raw).unwrap();e.finish().unwrap()
        };
        let mut tail=compress(b"{}");tail.push(0);
        assert!(load(&tail).is_err());
        let mut members=compress(b"{}");members.extend(compress(b"{}"));
        assert!(load(&members).is_err());
        assert!(load(&compress(&vec![b' ';16*1024*1024+1])).is_err());
    }
}
