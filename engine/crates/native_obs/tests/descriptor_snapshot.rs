//! Descriptor drift (OBS_FINAL_DESIGN.md §2.5): the descriptors this build generated from the
//! original game's code (atoms, links, flags per model, with the capture and decompiled-tree
//! hashes) equal the committed snapshot. A game update or a census change fails here with the
//! added/removed hooks, commands, reads and links per model. After review, rerun with
//! OBS_WRITE_DESCRIPTOR_SNAPSHOT=1 to commit the new snapshot.
use std::collections::BTreeSet;
use serde_json::Value;

const SNAPSHOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/census/descriptors.snapshot.json");

fn set(value: &Value) -> BTreeSet<String> {
    value.as_array().map_or_else(BTreeSet::new, |a| a.iter().map(|v| v.to_string()).collect())
}

#[test]
fn descriptor_snapshot_matches() {
    let current: Value = serde_json::from_str(sts2_native_obs::DESCRIPTORS_JSON).unwrap();
    if std::env::var_os("OBS_WRITE_DESCRIPTOR_SNAPSHOT").is_some() {
        std::fs::write(SNAPSHOT, sts2_native_obs::DESCRIPTORS_JSON).unwrap();
        return;
    }
    let committed: Value = serde_json::from_slice(&std::fs::read(SNAPSHOT).unwrap()).unwrap();
    if current == committed { return; }
    let mut diff = Vec::new();
    for key in ["capture", "census_tree_sha256"] {
        if current[key] != committed[key] { diff.push(format!("{key}: {} -> {}", committed[key], current[key])); }
    }
    for (family, names) in current["registries"].as_object().unwrap() {
        let (now, before) = (set(names), set(&committed["registries"][family]));
        let added: Vec<_> = now.difference(&before).collect();
        let removed: Vec<_> = before.difference(&now).collect();
        if !added.is_empty() || !removed.is_empty() { diff.push(format!("registry {family}: +{added:?} -{removed:?}")); }
    }
    let empty = serde_json::Map::new();
    let models = |v: &Value| v["models"].as_object().cloned().unwrap_or_else(|| empty.clone());
    let (now, before) = (models(&current), models(&committed));
    for name in now.keys().chain(before.keys()).collect::<BTreeSet<_>>() {
        let (a, b) = (before.get(name), now.get(name));
        match (a, b) {
            (None, Some(_)) => diff.push(format!("{name}: new model")),
            (Some(_), None) => diff.push(format!("{name}: removed model")),
            (Some(a), Some(b)) if a != b => {
                for field in ["atoms", "links"] {
                    let (x, y) = (set(&a[field]), set(&b[field]));
                    let added: Vec<_> = y.difference(&x).collect();
                    let removed: Vec<_> = x.difference(&y).collect();
                    if !added.is_empty() || !removed.is_empty() { diff.push(format!("{name} {field}: +{added:?} -{removed:?}")); }
                }
                if a["turn_end_in_hand"] != b["turn_end_in_hand"] {
                    diff.push(format!("{name} turn_end_in_hand: {} -> {}", a["turn_end_in_hand"], b["turn_end_in_hand"]));
                }
            }
            _ => {}
        }
    }
    panic!("descriptor drift against {SNAPSHOT} ({} changes):\n{}", diff.len(), diff.join("\n"));
}
