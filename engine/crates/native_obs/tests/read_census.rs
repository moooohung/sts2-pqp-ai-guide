//! Invariant C1 (OBS_FINAL_DESIGN.md §1.1): every game member the original decision code reads
//! (census/reads.json from tools/obs_census) is observable (obs_slots.toml), a descriptor atom,
//! presentation, or hidden (hidden.toml). The failure lists every unmapped member.
#[allow(dead_code)]
#[path = "../census_rules.rs"]
mod census_rules;
use std::collections::{BTreeMap, BTreeSet};
use census_rules::{Census, Class};
use regex::Regex;
use serde_json::Value;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
fn json(path: &str) -> Value { serde_json::from_slice(&std::fs::read(format!("{ROOT}/{path}")).unwrap()).unwrap() }
fn toml_table(path: &str) -> toml::Table { std::fs::read_to_string(format!("{ROOT}/{path}")).unwrap().parse().unwrap() }

/// A slot names a real field of the observation schema.
fn valid_slot(schema: &Value, slot: &str) -> bool {
    let names = |key: &str| schema[key].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_owned()).collect::<BTreeSet<_>>();
    let row = |name: &str| schema["rows"].as_array().unwrap().iter().find(|r| r["name"] == name).cloned();
    if let Some(kind) = slot.strip_prefix("row:") { return row(kind).is_some(); }
    if let Some(relation) = slot.strip_prefix("edge:") { return names("relations").contains(relation); }
    if let Some(family) = slot.strip_prefix("descriptor:") { return matches!(family, "Hook" | "Command" | "Read" | "Scope"); }
    let Some((kind, field)) = slot.split_once('.') else { return false };
    let Some(row) = row(kind) else { return false };
    field == "model" || names("flags").contains(field)
        || row["ids"].as_array().unwrap().iter().any(|id| id == field)
        || row["numeric"].as_array().unwrap().iter().any(|lane| lane["name"] == field)
}

#[test]
fn every_read_member_is_observable_or_hidden() {
    let reads = json("census/reads.json");
    let schema = json("schema.json");
    let slots = toml_table("census/obs_slots.toml");
    let hidden = toml_table("census/hidden.toml");
    let capture = json("../sim/data/v2/card.json")["capture"].clone();
    assert_eq!(reads["capture"], capture, "census/reads.json was taken from another game capture; rerun tools/obs_census");

    let census = Census::new(&slots, &hidden);
    let keywords = slots["keywords"].as_table().unwrap();
    let mut invalid: Vec<String> = census.exact.iter().map(|(key, slot)| (key, slot.as_str()))
        .chain(keywords.iter().map(|(key, slot)| (key, slot.as_str().unwrap())))
        .filter(|(_, slot)| !valid_slot(&schema, slot)).map(|(key, slot)| format!("{key} = {slot}")).collect();
    invalid.extend(census.slot_rules.iter().filter(|(_, slot)| !valid_slot(&schema, slot)).map(|(rule, slot)| format!("{rule} = {slot}")));
    assert!(invalid.is_empty(), "obs_slots.toml names fields the schema does not have: {invalid:#?}");

    let allowed: Vec<Regex> = json("census/unresolved_allow.json")["allow"].as_array().unwrap().iter().map(|rule| {
        assert!(!rule["why"].as_str().unwrap().trim().is_empty(), "every allowed unresolved access states why");
        Regex::new(rule["match"].as_str().unwrap()).unwrap()
    }).collect();
    let mut unmapped = BTreeMap::<String, String>::new();
    let mut counts = BTreeMap::<&str, usize>::new();
    for (class, entry) in reads["classes"].as_object().unwrap() {
        for (member, body) in entry["members"].as_object().unwrap() {
            for read in body["reads"].as_array().unwrap() {
                if read["access"] == "write" { continue; }
                let name = read["member"].as_str().unwrap();
                let key = format!("{}|{name}", read["ns"].as_str().unwrap());
                let at = || format!("{class}.{member} ({}:{})", entry["file"].as_str().unwrap(), read["line"]);
                if name == "CardModel.Keywords" {
                    // Keywords.Contains(CardKeyword.X): each keyword the member names needs its own slot.
                    let named: Vec<&str> = body["constants"].as_array().unwrap().iter()
                        .filter_map(|c| c["value"].as_str()).filter(|c| c.starts_with("CardKeyword.")).collect();
                    if named.is_empty() { unmapped.entry(format!("{key} (no CardKeyword constant)")).or_insert_with(at); }
                    for keyword in named.into_iter().filter(|k| !keywords.contains_key(*k)) {
                        unmapped.entry(format!("{key} {keyword}")).or_insert_with(at);
                    }
                    *counts.entry("keyword").or_default() += 1;
                    continue;
                }
                let category = match census.classify(read["ns"].as_str().unwrap(), name) {
                    Some(Class::Slot(_)) => "slot",
                    Some(Class::Presentation) => "presentation",
                    Some(Class::Hidden) => "hidden",
                    None => { unmapped.entry(key).or_insert_with(at); continue; }
                };
                *counts.entry(category).or_default() += 1;
            }
            // An access Roslyn could not bind is unknown state: only reviewed compiler helpers pass.
            for access in body["unresolved"].as_array().unwrap() {
                let key = format!("{}|{}", entry["file"].as_str().unwrap(), access["expression"].as_str().unwrap());
                if !allowed.iter().any(|rule| rule.is_match(&key)) {
                    unmapped.entry(format!("unresolved {key}")).or_insert_with(|| format!("{class}.{member} line {}", access["line"]));
                }
            }
        }
    }
    // C1 covers Runs/* decision code (OBS_FINAL_DESIGN.md §1.1).
    for prefix in ["Models/", "Rewards/", "Rooms/", "Runs/"] {
        assert!(reads["classes"].as_object().unwrap().values().any(|c| c["file"].as_str().unwrap().starts_with(prefix)),
            "census/reads.json has no {prefix} classes; rerun tools/obs_census");
    }
    eprintln!("read census: {counts:?}, {} unmapped", unmapped.len());
    assert!(unmapped.is_empty(), "{} game members are read but neither observable nor hidden:\n{}",
        unmapped.len(), unmapped.iter().map(|(k, at)| format!("  {k}  e.g. {at}")).collect::<Vec<_>>().join("\n"));
}
