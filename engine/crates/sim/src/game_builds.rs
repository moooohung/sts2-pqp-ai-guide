//! Reviewed admission roles, distinct from immutable original-DLL evidence pins.
pub struct GameBuild {
    pub version: &'static str,
    pub dll_sha256: &'static str,
    pub vanilla_fingerprint: &'static str,
    pub ai_play_fingerprint: &'static str,
    pub characters: &'static [&'static str],
    pub simulator_target: bool,
    pub ai_play_publish: bool,
    pub evidence_only: bool,
    pub human_replay: &'static [[&'static str; 2]],
}
include!(concat!(env!("OUT_DIR"), "/game_builds.rs"));

pub fn accepts_recording(hash: &str, schema: &str, action: &str) -> bool {
    BUILDS.iter().any(|b| b.dll_sha256 == hash &&
        b.human_replay.iter().any(|p| p[0] == schema && p[1] == action))
}

pub fn publishing_version(hash: &str) -> Option<&'static str> {
    (TARGET.ai_play_publish && TARGET.dll_sha256 == hash).then_some(TARGET.version)
}

pub fn accepts_character(hash: &str, character: &str) -> bool {
    BUILDS.iter().any(|b| b.dll_sha256 == hash && !b.human_replay.is_empty() &&
        b.characters.contains(&character))
}

#[cfg(test)]
#[path = "../build_game_builds.rs"]
mod table_tests;
