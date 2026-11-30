//! The read census's classification (census/obs_slots.toml, census/hidden.toml) and the
//! descriptor extractor's lowering rules (census/describe_rules.toml). Shared by the build
//! script (build_descriptors.rs) and the tests, so both decide from one source. Closed: an
//! enum, pile or read that no reviewed entry covers is an error, never a silent skip.
use std::collections::{BTreeMap, BTreeSet};
use regex::Regex;

/// Where the read census puts one game member.
#[derive(Debug, PartialEq)]
pub enum Class { Slot(String), Presentation, Hidden }

pub struct Census {
    pub exact: BTreeMap<String, String>,
    hidden: BTreeSet<String>,
    pub slot_rules: Vec<(Regex, String)>,
    presentation: Vec<Regex>,
    hidden_rules: Vec<Regex>,
}

fn rules(table: &toml::Table, key: &str) -> Vec<(Regex, String)> {
    table.get(key).and_then(|v| v.as_array()).map_or_else(Vec::new, |rules| rules.iter().map(|rule| {
        let why = rule["why"].as_str().unwrap();
        assert!(!why.trim().is_empty(), "every census rule states why");
        (Regex::new(rule["match"].as_str().unwrap()).unwrap(), rule.get("slot").and_then(|s| s.as_str()).unwrap_or("").to_owned())
    }).collect())
}
fn reasons(table: &toml::Table, key: &str) -> BTreeMap<String, String> {
    table.get(key).and_then(|t| t.as_table()).map_or_else(BTreeMap::new, |t| t.iter().map(|(k, v)| {
        let why = v.as_str().unwrap();
        assert!(!why.trim().is_empty(), "[{key}] {k} states no reason");
        (k.clone(), why.to_owned())
    }).collect())
}

impl Census {
    pub fn new(slots: &toml::Table, hidden: &toml::Table) -> Self {
        Census {
            exact: slots["slots"].as_table().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_owned())).collect(),
            hidden: hidden["hidden"].as_table().unwrap().keys().cloned().collect(),
            slot_rules: rules(slots, "rule"),
            presentation: rules(slots, "presentation").into_iter().map(|(rule, _)| rule).collect(),
            hidden_rules: rules(hidden, "rule").into_iter().map(|(rule, _)| rule).collect(),
        }
    }
    /// Exact keys win over rules; rules apply in order to "namespace|member".
    pub fn classify(&self, ns: &str, member: &str) -> Option<Class> {
        if let Some(slot) = self.exact.get(member) { return Some(Class::Slot(slot.clone())); }
        if self.hidden.contains(member) { return Some(Class::Hidden); }
        let key = format!("{ns}|{member}");
        if let Some((_, slot)) = self.slot_rules.iter().find(|(rule, _)| rule.is_match(&key)) { return Some(Class::Slot(slot.clone())); }
        if self.presentation.iter().any(|rule| rule.is_match(&key)) { return Some(Class::Presentation); }
        if self.hidden_rules.iter().any(|rule| rule.is_match(&key)) { return Some(Class::Hidden); }
        None
    }
}

pub struct Lowering {
    filter_enums: BTreeSet<String>,
    ignored_enums: BTreeMap<String, String>,
    piles: BTreeMap<String, usize>,
    ignored_piles: BTreeMap<String, String>,
    read_atoms: BTreeSet<String>,
    scopes: BTreeSet<String>,
}

impl Lowering {
    /// `pile_kinds`: our PileKind registry, which every [piles] entry must name.
    pub fn new(rules: &toml::Table, pile_kinds: &[String]) -> Self {
        let list = |name: &str| -> BTreeSet<String> { rules[name].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_owned()).collect() };
        let piles = rules["piles"].as_table().unwrap().iter().map(|(game, ours)| {
            let ours = ours.as_str().unwrap();
            let kind = pile_kinds.iter().position(|p| p == ours).unwrap_or_else(|| panic!("[piles] {game} = {ours}: not a PileKind"));
            (game.clone(), kind)
        }).collect();
        let lowering = Lowering { filter_enums: list("filter_enums"), ignored_enums: reasons(rules, "ignored_enums"), piles,
            ignored_piles: reasons(rules, "ignored_piles"), read_atoms: list("reads"),
            scopes: rules["scopes"].as_table().unwrap().keys().cloned().collect() };
        let both: Vec<_> = lowering.filter_enums.iter().filter(|e| lowering.ignored_enums.contains_key(*e)).collect();
        assert!(both.is_empty(), "enums both filtered and ignored: {both:?}");
        lowering
    }
    /// A constant of `enumeration` in a read member: Ok(true) a filter atom of that read,
    /// Ok(false) a reviewed non-filter enum ([ignored_enums]).
    pub fn constant(&self, enumeration: &str) -> Result<bool, String> {
        if self.filter_enums.contains(enumeration) { return Ok(true); }
        if self.ignored_enums.contains_key(enumeration) { return Ok(false); }
        Err(format!("enum {enumeration} is neither a filter_enums entry nor in [ignored_enums]"))
    }
    /// Our PileKind ordinal for a game PileType member; None when reviewed as not a pile.
    pub fn pile(&self, member: &str) -> Result<Option<usize>, String> {
        if let Some(&kind) = self.piles.get(member) { return Ok(Some(kind)); }
        if self.ignored_piles.contains_key(member) { return Ok(None); }
        Err(format!("PileType.{member} is neither in [piles] nor in [ignored_piles]"))
    }
    /// Ok(true): a Read atom. Ok(false): not lowered, and the read census carries it elsewhere.
    /// A read the census does not know, or one the census says a Read/Scope atom carries but
    /// the lowering has no such atom for, is an error.
    pub fn read(&self, census: &Census, ns: &str, member: &str) -> Result<bool, String> {
        if self.read_atoms.contains(member) { return Ok(true); }
        match census.classify(ns, member) {
            None => Err(format!("read {ns}|{member} is neither a Read atom nor in the read census")),
            Some(Class::Slot(slot)) if slot == "descriptor:Read" =>
                Err(format!("the read census says a Read atom carries {member}, but describe_rules.toml `reads` lacks it")),
            Some(Class::Slot(slot)) if slot == "descriptor:Scope" && !self.scopes.contains(member) =>
                Err(format!("the read census says a Scope atom carries {member}, but [scopes] lacks it")),
            Some(_) => Ok(false),
        }
    }
}
