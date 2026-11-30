//! The game build a trainer binary simulates, stamped into every checkpoint it writes
//! (`state.json` key [`STATE_KEY`]), and the rule under which a checkpoint may be published.
//!
//! Three identities stay distinct: the game version and the original `sts2.dll` the compiled
//! simulator target was gated against (`game_builds.json`), and the original DLL the
//! observation identity was captured from, which may stay on an older build while the
//! observation schema is unchanged.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sts2_sim::game_builds::{self, GameBuild};

pub const STATE_KEY: &str = "simulator";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SimulatedBuild {
    pub game_version: String,
    pub game_dll_sha256: String,
    pub observation_capture_dll: String,
    /// First update this run trained under this build: the resume point of the first session
    /// that ran it (0 for a run started on it). Checkpoints up to it hold no such update.
    pub since_update: u64,
}

fn capture() -> String { crate::ORIGINAL_DLL_CAPTURE.to_ascii_lowercase() }

impl SimulatedBuild {
    /// What this binary simulates: its compiled game-build target.
    pub fn compiled(since_update: u64) -> Self { Self::of(game_builds::TARGET, since_update) }
    fn of(build: &GameBuild, since_update: u64) -> Self {
        Self { game_version: build.version.into(), game_dll_sha256: build.dll_sha256.into(),
            observation_capture_dll: capture(), since_update }
    }
    fn same_build(&self, other: &Self) -> bool {
        self.game_version == other.game_version && self.game_dll_sha256 == other.game_dll_sha256
            && self.observation_capture_dll == other.observation_capture_dll
    }
    /// The record of a session this binary resumes at `next_update` from a checkpoint carrying
    /// `previous`: the same build keeps the update it started at; another build, no record (a
    /// trainer from before stamping) or a start beyond the resume point starts at this resume.
    pub fn resumed(previous: Option<&Self>, next_update: u64) -> Self {
        let now = Self::compiled(next_update);
        match previous {
            Some(p) if p.same_build(&now) && p.since_update <= next_update => Self { since_update: p.since_update, ..now },
            _ => now,
        }
    }
    /// The record a checkpoint state carries; `None` for checkpoints written before stamping.
    pub fn from_state(state: &Value) -> Result<Option<Self>, String> {
        match state.get(STATE_KEY) {
            None | Some(Value::Null) => Ok(None),
            Some(value) => serde_json::from_value(value.clone()).map(Some)
                .map_err(|e| format!("malformed checkpoint {STATE_KEY} record: {e}")),
        }
    }
}

/// The game build checkpoint `checkpoint_update_<update>` may be published under by a binary
/// built from this game-build table: the build its trainer simulated, only if this table grants
/// that build AI-play publication (only the simulator target can be granted), its observation
/// identity is this binary's, and at least one update was trained under it. Every refusal
/// names its reason; nothing is relabelled.
pub fn publishable(record: Option<&SimulatedBuild>, update: u64) -> Result<&'static GameBuild, String> {
    let record = record.ok_or_else(|| format!("checkpoint_update_{update} carries no {STATE_KEY} record: \
        it was written by a trainer that did not stamp the game build it simulated, so it cannot be \
        published automatically"))?;
    let name = format!("{} ({})", record.game_version, record.game_dll_sha256);
    let build = game_builds::BUILDS.iter().find(|b| b.dll_sha256 == record.game_dll_sha256)
        .ok_or_else(|| format!("checkpoint_update_{update} was trained on game {name}, which this \
            binary's game-build table does not list; refusing publication"))?;
    if build.version != record.game_version {
        return Err(format!("checkpoint_update_{update} records game {name}, but the game-build table \
            names that DLL {}; refusing publication", build.version));
    }
    if game_builds::publishing_version(&record.game_dll_sha256) != Some(build.version) {
        let target = game_builds::TARGET;
        return Err(format!("checkpoint_update_{update} was trained on game {name}, which this binary's \
            game-build table does not grant AI-play publication (it publishes only {} ({}){}); \
            refusing publication", target.version, target.dll_sha256,
            if target.ai_play_publish { "" } else { ", and its target is not granted either" }));
    }
    if record.observation_capture_dll != capture() {
        return Err(format!("checkpoint_update_{update} observation identity {} differs from this \
            binary's {}; refusing publication", record.observation_capture_dll, capture()));
    }
    if update <= record.since_update {
        return Err(format!("checkpoint_update_{update} holds no update trained on game {name}: the run \
            switched to it at update {}; the first publishable checkpoint is after it", record.since_update));
    }
    Ok(build)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(build: &GameBuild, since: u64) -> SimulatedBuild { SimulatedBuild::of(build, since) }
    fn row(version: &str) -> &'static GameBuild {
        game_builds::BUILDS.iter().find(|b| b.version == version).unwrap()
    }

    #[test]
    fn compiled_identity_is_the_gated_target_with_the_observation_capture_kept_apart() {
        let r = SimulatedBuild::compiled(7);
        assert_eq!((r.game_version.as_str(), r.game_dll_sha256.as_str()), ("0.114.0",
            "ddceb87905b6096deb7be975922e24a53992453675df26df545b1c46b1826c5d"));
        assert_eq!(r.observation_capture_dll, "ddceb87905b6096deb7be975922e24a53992453675df26df545b1c46b1826c5d");
        assert_eq!(r.since_update, 7);
        let state = serde_json::json!({ STATE_KEY: r });
        assert_eq!(SimulatedBuild::from_state(&state).unwrap(), Some(SimulatedBuild::compiled(7)));
        assert_eq!(SimulatedBuild::from_state(&serde_json::json!({})).unwrap(), None);
        assert!(SimulatedBuild::from_state(&serde_json::json!({ STATE_KEY: {"game_version": "0.113.1"} })).is_err());
    }

    #[test]
    fn a_resume_on_a_new_simulator_restarts_the_build_history_at_the_resume_point() {
        // Same build: the run keeps the update it switched at.
        let same = SimulatedBuild::compiled(25975);
        assert_eq!(SimulatedBuild::resumed(Some(&same), 27132).since_update, 25975);
        // A checkpoint of the previous pin, or one written before stamping, switches here.
        for version in ["0.113.0", "0.113.1"] {
            let old = record(row(version), 0);
            assert_eq!(SimulatedBuild::resumed(Some(&old), 27132), SimulatedBuild::compiled(27132));
        }
        assert_eq!(SimulatedBuild::resumed(None, 27132), SimulatedBuild::compiled(27132));
        // A start beyond the resume point (counters reset by a migration) is not trusted.
        assert_eq!(SimulatedBuild::resumed(Some(&SimulatedBuild::compiled(500)), 20).since_update, 20);
    }

    #[test]
    fn only_checkpoints_trained_on_the_granted_target_after_the_switch_are_publishable() {
        let switched = SimulatedBuild::compiled(27132);
        assert!(publishable(Some(&switched), 27132).err().unwrap().contains("holds no update trained"));
        let build = publishable(Some(&switched), 27133).unwrap();
        assert_eq!((build.version, build.dll_sha256), (game_builds::TARGET.version, game_builds::TARGET.dll_sha256));
        assert!(publishable(None, 27133).err().unwrap().contains("carries no simulator record"));
    }

    #[test]
    fn builds_the_table_does_not_grant_are_refused_loudly() {
        // Previous pins are listed but not granted publication.
        for version in ["0.113.0", "0.113.1"] {
            let error = publishable(Some(&record(row(version), 0)), 27000).err().unwrap();
            assert!(error.contains(version) && error.contains("does not grant AI-play publication"), "{error}");
        }
        // An unknown game build (a newer pin this binary was not built for).
        let mut unknown = SimulatedBuild::compiled(0);
        unknown.game_version = "0.115.0".into();
        unknown.game_dll_sha256 = "1".repeat(64);
        assert!(publishable(Some(&unknown), 10).err().unwrap().contains("does not list"));
        // A record pairing a version with another build's DLL is never relabelled.
        let mut mislabelled = SimulatedBuild::compiled(0);
        mislabelled.game_version = "0.113.0".into();
        assert!(publishable(Some(&mislabelled), 10).err().unwrap().contains("names that DLL 0.114.0"));
        let mut observation = SimulatedBuild::compiled(0);
        observation.observation_capture_dll = "2".repeat(64);
        assert!(publishable(Some(&observation), 10).err().unwrap().contains("observation identity"));
    }
}
