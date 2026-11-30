//! Original-DLL arrow-command transition, NOT acceptance of a complete run.
//! The focus recorder ends truncated; only its explicit initial -> first-shot
//! boundary is used here. Full solo/MP run acceptance remains a separate gate.
use serde_json::Value;
use std::{fs::File, io::{BufRead, BufReader}, path::PathBuf};
use sts2_sim::card;
use sts2_sim::fool::arrows::{ArrowState, ArrowStatus};

fn field<'a>(value: &'a Value, name: &str) -> &'a Value {
    value.get(name).unwrap_or_else(|| panic!("capture field missing: {name}"))
}
fn slots(value: &Value) -> Vec<ArrowStatus> {
    value.as_array().expect("ordered captured arrow slots").iter().map(|arrow| {
        let status = match field(arrow, "status").as_str().expect("arrow status") {
            "Retrieved" => ArrowStatus::Retrieved,
            "Away" => ArrowStatus::Away,
            other => panic!("unknown source ArrowStatus: {other}"),
        };
        status
    }).collect()
}
fn powers(enemy: &Value) -> &[Value] {
    field(enemy, "power_instances").as_array().expect("captured power instances")
}

#[test]
#[ignore = "requires the external ddceb879 targeted/fool capture directory in STS2_FOOL_CAPTURE_ROOT"]
fn original_dll_initial_to_first_shot_arrow_and_impaled_transition() {
    let root = PathBuf::from(std::env::var("STS2_FOOL_CAPTURE_ROOT").expect("STS2_FOOL_CAPTURE_ROOT"));
    let index: Value = serde_json::from_reader(File::open(root.join("index.json")).expect("original capture index")).unwrap();
    assert_eq!(field(&index, "game_dll_sha256").as_str().unwrap().to_ascii_lowercase(),
        "ddceb87905b6096deb7be975922e24a53992453675df26df545b1c46b1826c5d");
    let name = "fool-focus-foolish_shot-4600300-original.jsonl";
    assert!(field(&index, "files").as_array().unwrap().iter()
        .any(|file| field(file, "file").as_str() == Some(name)), "fixture must belong to source index");
    let rows: Vec<Value> = BufReader::new(File::open(root.join(name)).expect("original first-shot recording"))
        .lines().map(|line| serde_json::from_str(&line.unwrap()).expect("original JSONL row")).collect();
    let shot = rows.iter().position(|row| row.get("action").is_some_and(|action|
        action.get("kind").and_then(Value::as_str) == Some("play")
        && action.get("card").and_then(Value::as_str) == Some("FOOLISH_SHOT")))
        .expect("recorded Foolish Shot");
    let before = field(&rows[shot - 1], "data");
    let after = field(&rows[shot], "data");
    assert_eq!(field(before, "character").as_str(), Some("FOOL"));
    assert_eq!(field(&rows[shot], "status").as_str(), Some("ok"));
    let target_index = field(field(&rows[shot], "action"), "target").as_u64().unwrap() as usize;
    let before_enemies = field(field(before, "state"), "enemies").as_array().unwrap();
    let after_enemies = field(field(after, "state"), "enemies").as_array().unwrap();
    assert!(powers(&before_enemies[target_index]).iter()
        .all(|power| field(power, "id").as_str() != Some("IMPALED_POWER")));
    let impaled = powers(&after_enemies[target_index]).iter()
        .find(|power| field(power, "id").as_str() == Some("IMPALED_POWER")).expect("captured Impaled");
    let applier: card::CId = field(impaled, "applier").as_u64().unwrap().try_into().unwrap();
    let target: card::CId = field(field(&rows[shot], "action"), "target_id").as_u64().unwrap().try_into().unwrap();
    let initial = slots(field(before, "arrows"));
    let mut state = ArrowState::new(applier, initial.len());
    for (arrow, &status) in state.arrows.iter_mut().zip(&initial) {
        arrow.status = status;
    }
    let slot = state.try_shoot().expect("captured available arrow");
    state.impale(slot, target);
    assert_eq!(state.arrows.iter().map(|a| a.status).collect::<Vec<_>>(),
        slots(field(after, "arrows")));
    let captured_counter = field(impaled, "vars").as_array().unwrap().iter()
        .find(|var| field(var, "name").as_str() == Some("HitCounter"))
        .map(|var| field(var, "base_value").as_i64().unwrap()).expect("captured HitCounter");
    assert_eq!(i64::from(state.impaled[0].hit_counter), captured_counter);
    assert_eq!(state.impaled[0].applier, applier);
}
