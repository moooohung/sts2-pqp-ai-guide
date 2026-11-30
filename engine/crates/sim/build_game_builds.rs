use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, fmt::Write, path::Path};

#[derive(Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Table {
    pub format_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gate_capture_version: Option<String>,
    pub builds: Vec<Build>,
}

#[derive(Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Build {
    pub version: String,
    pub dll_sha256: String,
    pub vanilla_fingerprint: String,
    pub ai_play_fingerprint: String,
    pub characters: Vec<String>,
    pub simulator_target: bool,
    pub ai_play_publish: bool,
    pub evidence_only: bool,
    pub human_replay: Vec<[String; 2]>,
}

pub fn parse(data: &str) -> Result<Table, String> {
    macro_rules! require {
        ($condition:expr, $message:literal) => {
            if !$condition { return Err($message.into()); }
        };
    }
    let table: Table = serde_json::from_str(data).map_err(|e| e.to_string())?;
    require!(table.format_version == 1, "unsupported build table");
    let mut hashes = BTreeSet::new();
    let mut versions = BTreeSet::new();
    for b in &table.builds {
        for hash in [&b.dll_sha256, &b.vanilla_fingerprint, &b.ai_play_fingerprint] {
            require!(hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)), "invalid SHA256");
        }
        require!(hashes.insert(&b.dll_sha256) && versions.insert(&b.version), "duplicate build");
        require!(!b.version.is_empty() && b.version.len() <= 64 &&
            b.version.bytes().all(|c| c.is_ascii_alphanumeric() || b".+-_".contains(&c)), "invalid version");
        let mut chars = BTreeSet::new();
        require!(!b.characters.is_empty(), "missing characters");
        for c in &b.characters {
            require!(!c.is_empty() && c.bytes().all(|v| v.is_ascii_uppercase() || v == b'_') && chars.insert(c), "invalid character");
        }
        let mut pairs = BTreeSet::new();
        for p in &b.human_replay {
            require!(implemented_replay_pair(&p[0], &p[1]) &&
                pairs.insert(p), "invalid replay pair");
        }
        require!(!b.evidence_only || (!b.simulator_target && !b.ai_play_publish && b.human_replay.is_empty()), "evidence grants admission");
        require!(!b.ai_play_publish || b.simulator_target, "publishing requires target");
    }
    require!(table.builds.iter().any(|b| b.simulator_target), "missing target");
    require!(table.gate_capture_version.as_ref().is_none_or(|version| versions.contains(version)), "missing gate capture build");
    Ok(table)
}

// The replay reader implements these four combinations; unlike the site it
// retains v1 inspection on both input schemas. V3 has no simulator decoder.
fn implemented_replay_pair(schema: &str, action: &str) -> bool {
    [
        ("sts2-human-run-v1", "sts2-native-input-v1"),
        ("sts2-human-run-v1", "sts2-native-input-v2"),
        ("sts2-human-run-v2", "sts2-native-input-v1"),
        ("sts2-human-run-v2", "sts2-native-input-v2"),
    ].contains(&(schema, action))
}

pub fn generate(out: &Path) {
    println!("cargo:rerun-if-changed=../../game_builds.json");
    let table = parse(include_str!("../../game_builds.json")).expect("invalid game_builds.json");
    let mut code = String::from("pub const BUILDS: &[GameBuild] = &[\n");
    for b in &table.builds {
        writeln!(code, "GameBuild {{ version: {:?}, dll_sha256: {:?}, vanilla_fingerprint: {:?}, ai_play_fingerprint: {:?}, characters: &{:?}, simulator_target: {}, ai_play_publish: {}, evidence_only: {}, human_replay: &{:?} }},",
            b.version, b.dll_sha256, b.vanilla_fingerprint, b.ai_play_fingerprint,
            b.characters, b.simulator_target, b.ai_play_publish, b.evidence_only, b.human_replay).unwrap();
    }
    let target = table.builds.iter().rposition(|b| b.simulator_target).unwrap();
    writeln!(code, "];\npub const TARGET: &GameBuild = &BUILDS[{target}];").unwrap();
    std::fs::write(out.join("game_builds.rs"), code).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn append_selects_target_without_relabeling_evidence() {
        let mut doc: serde_json::Value = serde_json::from_str(include_str!("../../game_builds.json")).unwrap();
        let builds = doc["builds"].as_array_mut().unwrap();
        let original = builds.clone();
        let mut next = builds.last().unwrap().clone();
        next["version"] = "0.113.99".into();
        next["dll_sha256"] = "1".repeat(64).into();
        builds.push(next);
        assert_eq!(&builds[..original.len()], original.as_slice());
        let table = parse(&doc.to_string()).unwrap();
        let target = table.builds.iter().rfind(|b| b.simulator_target).unwrap();
        assert_eq!(target.version, "0.113.99");
        assert_eq!(target.dll_sha256, "1".repeat(64));
        assert!(table.builds[0].evidence_only);
        assert!(table.builds[0].human_replay.is_empty());
    }

    #[test]
    fn malformed_table_fails_closed() {
        let raw = include_str!("../../game_builds.json");
        for invalid in [
            raw.replace("\"format_version\": 1", "\"format_version\": 1, \"format_version\": 1"),
            raw.replace("\"format_version\": 1", "\"format_version\": 1, \"unknown\": 1"),
            raw.replace("\"simulator_target\": true", "\"simulator_target\": false"),
            raw.replace("\"evidence_only\": true", "\"evidence_only\": null"),
        ] {
            assert!(parse(&invalid).is_err());
        }
    }

    #[test]
    fn unsupported_pairs_and_unbound_roles_fail_closed() {
        let raw = include_str!("../../game_builds.json");
        for pair in [
            ["sts2-human-run-v3", "sts2-native-input-v2"],
            ["sts2-human-run-v2", "sts2-native-input-v99"],
            ["sts2-human-run-v99", "sts2-native-input-v1"],
            ["sts2-aiplay-run-v2", "sts2-native-obs-v1"],
        ] {
            let mut doc: serde_json::Value = serde_json::from_str(raw).unwrap();
            doc["builds"][2]["human_replay"] = serde_json::json!([pair]);
            assert!(parse(&doc.to_string()).is_err(), "unsupported pair: {pair:?}");
        }
        for (index, key, value) in [
            (0, "simulator_target", serde_json::json!(true)),
            (0, "ai_play_publish", serde_json::json!(true)),
            (1, "ai_play_publish", serde_json::json!(true)),
        ] {
            let mut doc: serde_json::Value = serde_json::from_str(raw).unwrap();
            doc["builds"][index][key] = value;
            assert!(parse(&doc.to_string()).is_err(), "unbound role: {index}/{key}");
        }
    }
}

#[cfg(test)]
#[path = "build_game_builds_history.rs"]
mod history;
