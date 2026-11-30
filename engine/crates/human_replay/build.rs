//! Checkpoint-v1 canonical values from the a6cc282c model capture
//! (`crates/sim/data/v2`): RelicModel/PotionModel CanonicalVars literals and
//! PowerModel ModelId entries. Non-literal vars are named as model state, never guessed.
use std::{fmt::Write, path::PathBuf};
use serde_json::Value;

/// Original Localization/DynamicVars/*Var.cs `defaultName` constants (a6cc282c).
fn default_name(ty: &str) -> Option<&str> {
    if let Some(power) = ty.strip_prefix("PowerVar<").and_then(|s| s.strip_suffix('>')) {
        return Some(power); // PowerVar.cs:12 base(typeof(T).Name, ...)
    }
    Some(match ty {
        "BlockVar" => "Block", "CardsVar" => "Cards", "DamageVar" => "Damage",
        "EnergyVar" => "Energy", "ForgeVar" => "Forge", "GoldVar" => "Gold",
        "HealVar" => "Heal", "HpLossVar" => "HpLoss", "MaxHpVar" => "MaxHp",
        "RepeatVar" => "Repeat", "StarsVar" => "Stars", "SummonVar" => "Summon",
        _ => return None,
    })
}
fn split_args(args: &str) -> Vec<&str> {
    let (mut depth, mut start, mut out) = (0, 0, Vec::new());
    for (i, c) in args.char_indices() {
        match c { '(' | '<' => depth += 1, ')' | '>' => depth -= 1,
            ',' if depth == 0 => { out.push(args[start..i].trim()); start = i + 1; } _ => {} }
    }
    if !args[start..].trim().is_empty() { out.push(args[start..].trim()); }
    out
}
/// The literal vars, and the names of vars whose value is model state (e.g. EmberTea.cs
/// `new DynamicVar("Combats", CombatsLeft)`), which only the model's mapping may fill.
fn canonical_vars(model: &str, source: &str) -> (Vec<(String, String)>, Vec<String>) {
    let (mut vars, mut state) = (Vec::new(), Vec::new());
    let mut rest = source;
    while let Some(at) = rest.find("new ") {
        rest = &rest[at + 4..];
        let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '<' | '>'))).unwrap_or(rest.len());
        let ty = &rest[..end];
        if !rest[end..].starts_with('(') || ty.starts_with('_') { continue; }
        let mut depth = 0;
        let close = rest[end..].char_indices().find(|&(_, c)| {
            if c == '(' { depth += 1 } else if c == ')' { depth -= 1 }
            depth == 0
        }).map(|(i, _)| end + i).unwrap();
        let args = split_args(&rest[end + 1..close]);
        rest = &rest[close..];
        let named = args.first().filter(|a| a.starts_with('"')).map(|a| a.trim_matches('"').to_string());
        let (name, value) = match ty {
            // StringVar.cs:7-8 base(name, 0m).
            "StringVar" => (named.expect("StringVar name"), "0"),
            "DynamicVar" | "IntVar" => (named.expect("DynamicVar name"), args[1]),
            _ => match named {
                Some(name) => (name, args[1]),
                None => (default_name(ty).unwrap_or_else(|| panic!("{model}: unaudited var type {ty}")).to_string(), args[0]),
            },
        };
        let literal = value.strip_suffix('m').unwrap_or(value);
        if literal.parse::<f64>().is_err() { state.push(name); continue; }
        vars.push((name, literal.to_string()));
    }
    vars.sort();
    state.sort();
    (vars, state)
}
/// `{function}`: models whose vars are all literals. `{function}_with_state`: the literal
/// vars and state-backed var names of the others.
fn emit_vars(code: &mut String, function: &str, models: &Value) {
    let all: Vec<_> = models["models"].as_array().unwrap().iter().map(|model| {
        let entry = model["entry"].as_str().unwrap();
        let source = model["members"].as_array().unwrap().iter().filter_map(|m| m["csharp"].as_str())
            .find(|m| m.contains(" CanonicalVars")).unwrap_or("");
        (entry, canonical_vars(entry, source))
    }).collect();
    writeln!(code, "pub(crate) fn {function}(entry: &str) -> Option<&'static [(&'static str, &'static str)]> {{ match entry {{").unwrap();
    for (entry, (vars, state)) in &all {
        if state.is_empty() { writeln!(code, "{entry:?} => Some(&{vars:?}),").unwrap(); }
    }
    code.push_str("_ => None, } }\n");
    writeln!(code, "#[allow(dead_code)] pub(crate) fn {function}_with_state(entry: &str) -> Option<(&'static [(&'static str, &'static str)], &'static [&'static str])> {{ match entry {{").unwrap();
    for (entry, (vars, state)) in &all {
        if !state.is_empty() { writeln!(code, "{entry:?} => Some((&{vars:?}, &{state:?})),").unwrap(); }
    }
    code.push_str("_ => None, } }\n");
}
fn main() {
    let data = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../sim/data");
    let load = |name: &str| -> Value {
        let path = data.join(name);
        println!("cargo:rerun-if-changed={}", path.display());
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    };
    let mut code = String::new();
    emit_vars(&mut code, "relic_vars", &load("v2/relic.json"));
    emit_vars(&mut code, "potion_vars", &load("v2/potion.json"));
    let originals = load("v2/power.json");
    let sim = load("powers.json");
    code.push_str("pub(crate) fn power_entry(key: &str) -> Option<&'static str> { match key {\n");
    for (key, power) in sim["powers"].as_object().unwrap() {
        let Some(class) = power["class"].as_str() else { continue };
        let original = originals["models"].as_array().unwrap().iter()
            .find(|m| m["class"].as_str() == Some(&format!("Powers.{class}")));
        if let Some(original) = original {
            writeln!(code, "{key:?} => Some({:?}),", original["entry"].as_str().unwrap()).unwrap();
        }
    }
    code.push_str("_ => None, } }\n");
    std::fs::write(PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("canonical.rs"), code).unwrap();
}
