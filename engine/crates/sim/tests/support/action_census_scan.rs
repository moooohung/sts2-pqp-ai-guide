//! Static census of player-initiated entry points in the original game C# (the decompiled
//! sts2.dll kept under sts2_dll_audit). A text scan suffices: every name matched below is a
//! unique C# identifier of the game, so no semantic binding (Roslyn) is needed.
//!
//! Entry kinds:
//! - `GameAction:<class>`: the player-queued `GameAction` subclasses (`GameActions/*.cs`).
//! - `Reward:<class>`: claimable reward buttons (`NRewardButton` -> `Reward.OnSelect`).
//! - `RestSiteOption:<class>`: rest-site buttons (`NRestSiteButton`).
//! - `CardRewardAlternative:<id>`: extra buttons of the card reward screen.
//! - `Selection:<cmd>.<method>`: selection prompts a player answers (`*SelectCmd`).
//! - `UiHandler:<node>.<method>`: a `Nodes/**` method that reaches a synchronized local
//!   choice API (`SINKS`) directly or through a non-UI method that enqueues a `GameAction`.
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub const DEFAULT_ROOT: &str = "D:/Download/nabi/sts2_dll_audit/objects/\
0861BFA1DF347538D932F22D580E75420F08082792EB914E53B4882764ACDBE9/csharp/MegaCrit/sts2/Core";

/// Game APIs through which one local player's choice reaches synchronized game state:
/// the action queue, the `*Synchronizer` local-choice methods and merchant purchases.
const SINKS: &[&str] = &[
    "RequestEnqueue", "SelectLocalReward", "SkipLocalRewardsSet", "ChooseLocalOption",
    "PickRelicLocally", "SkipRelicLocally", "SetLocalPlayerReady", "DoLocalMerchantCardRemoval",
    "DoLocalTreasureRoomRewards", "DoLocalCrystalSphereRewards", "OnTryPurchaseWrapper",
    "SyncLocalChoice", "RequestResumeActionAfterPlayerChoice",
    // CrystalSphereMinigame: the event's custom screen drives the minigame entity directly.
    "CellClicked", "SetTool",
    // Proceed buttons of terminal reward screens (crystal sphere, last rewards).
    "ProceedFromTerminalRewardsScreen",
];

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Entry {
    pub id: String,
    pub file: String,
    pub reaches: Vec<String>,
}

struct Class { name: String, base: Option<String>, is_abstract: bool, file: String }
struct Method { class: String, name: String, header: String, body: String, file: String }

#[derive(Default)]
struct Parsed { classes: Vec<Class>, methods: Vec<Method> }

fn ident_before_paren(line: &str) -> Option<String> {
    let head = &line[..line.find('(')?];
    let head = head.trim_end();
    // Drop a generic parameter list `Name<T>` by matching its angle brackets.
    let head = if head.ends_with('>') {
        let mut depth = 0;
        let open = head.char_indices().rev().find(|&(_, c)| {
            depth += match c { '>' => 1, '<' => -1, _ => 0 };
            depth == 0
        })?.0;
        &head[..open]
    } else {
        head
    };
    let name: String = head.chars().rev().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
    (!name.is_empty()).then(|| name.chars().rev().collect())
}

fn word_after<'a>(line: &'a str, keyword: &str) -> Option<&'a str> {
    let at = line.split_whitespace().position(|w| w == keyword)?;
    line.split_whitespace().nth(at + 1).map(|w| w.split(['<', ':', '(']).next().unwrap_or(w))
}

enum Scope { Class(String), Method(usize), Block }

fn parse_file(rel: &str, src: &str, out: &mut Parsed) {
    let mut scopes: Vec<Scope> = Vec::new();
    let mut pending: Option<Scope> = None;
    for raw in src.lines() {
        let line = raw.trim();
        if line == "{" {
            scopes.push(pending.take().unwrap_or(Scope::Block));
            continue;
        }
        if line == "}" || line == "};" || line.starts_with("})") {
            scopes.pop();
            continue;
        }
        for scope in &scopes {
            if let Scope::Method(i) = scope {
                out.methods[*i].body.push_str(line);
                out.methods[*i].body.push('\n');
            }
        }
        let in_class = matches!(scopes.last(), None | Some(Scope::Class(_)));
        if !in_class || line.is_empty() || line.starts_with('[') || line.starts_with("//") {
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        let kind = ["class", "struct", "interface", "record"].into_iter().find(|k| words.contains(k));
        if let Some(kind) = kind.filter(|_| !line.contains('=') && !line.contains('(') || line.contains("record")) {
            let Some(name) = word_after(line, kind) else { continue };
            let base = line.split_once(" : ").map(|(_, rest)| {
                rest.split([',', '<', ' ']).next().unwrap_or(rest).trim().to_string()
            });
            out.classes.push(Class { name: name.to_string(), base, is_abstract: words.contains(&"abstract"),
                file: rel.to_string() });
            if !line.ends_with(';') && !line.ends_with('}') {
                pending = Some(Scope::Class(name.to_string()));
            }
            continue;
        }
        let Some(Scope::Class(class)) = scopes.last() else { continue };
        let paren = line.find('(');
        let assign = line.find('=').filter(|&i| !line[i..].starts_with("=>"));
        if paren.is_none() || assign.is_some_and(|a| a < paren.unwrap()) {
            continue;
        }
        let Some(name) = ident_before_paren(line) else { continue };
        out.methods.push(Method { class: class.clone(), name, header: line.to_string(),
            body: String::new(), file: rel.to_string() });
        let index = out.methods.len() - 1;
        if line.ends_with(';') {
            out.methods[index].body = line.to_string();
        } else {
            pending = Some(Scope::Method(index));
        }
    }
}

fn walk(dir: &Path, root: &Path, out: &mut Parsed) {
    let mut entries: Vec<_> = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|e| e.unwrap().path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            walk(&path, root, out);
        } else if path.extension().is_some_and(|e| e == "cs") {
            let rel = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            parse_file(&rel, &std::fs::read_to_string(&path).unwrap(), out);
        }
    }
}

fn calls(body: &str, name: &str) -> bool {
    body.match_indices(name).any(|(i, _)| {
        let before = body[..i].chars().next_back();
        let after = &body[i + name.len()..];
        !before.is_some_and(|c| c.is_alphanumeric() || c == '_') && (after.starts_with('(') || after.starts_with("<"))
    })
}

pub fn scan(root: &Path) -> Vec<Entry> {
    let mut parsed = Parsed::default();
    walk(root, root, &mut parsed);
    let bases: BTreeMap<&str, Option<&str>> = parsed.classes.iter()
        .map(|c| (c.name.as_str(), c.base.as_deref())).collect();
    let derives = |class: &str, ancestor: &str| {
        let mut current = bases.get(class).copied().flatten();
        for _ in 0..16 {
            match current {
                Some(base) if base == ancestor => return true,
                Some(base) => current = bases.get(base).copied().flatten(),
                None => return false,
            }
        }
        false
    };
    let mut entries = BTreeSet::new();
    let mut push = |id: String, file: &str, reaches: Vec<String>| {
        entries.insert(Entry { id, file: file.to_string(), reaches });
    };
    for class in parsed.classes.iter().filter(|c| !c.is_abstract) {
        let kind = if class.file.starts_with("GameActions/") && !class.file.starts_with("GameActions/Multiplayer/")
            && !class.name.starts_with("Net") && derives(&class.name, "GameAction") {
            "GameAction"
        } else if class.file.starts_with("Rewards/") && derives(&class.name, "Reward") {
            "Reward"
        } else if derives(&class.name, "RestSiteOption") {
            "RestSiteOption"
        } else {
            continue;
        };
        push(format!("{kind}:{}", class.name), &class.file, Vec::new());
    }
    for method in &parsed.methods {
        if method.class.ends_with("SelectCmd") && method.header.starts_with("public static")
            && method.header.contains("Task") {
            push(format!("Selection:{}.{}", method.class, method.name), &method.file, Vec::new());
        }
        for (i, _) in method.body.match_indices("new CardRewardAlternative(\"") {
            let rest = &method.body[i + "new CardRewardAlternative(\"".len()..];
            let id = &rest[..rest.find('"').unwrap()];
            push(format!("CardRewardAlternative:{id}"), &method.file, Vec::new());
        }
    }
    // Non-UI methods that enqueue a GameAction for the local player, directly or through a
    // method of their own class (CardModel.TryManualPlay -> EnqueueManualPlay ->
    // RequestEnqueue), so a UI handler calling them reaches the action queue.
    let mut owned: BTreeSet<(&str, &str)> = BTreeSet::new();
    loop {
        let before = owned.len();
        for m in &parsed.methods {
            if m.file.starts_with("Nodes/") || m.file.starts_with("GameActions/")
                || SINKS.contains(&m.name.as_str()) || owned.contains(&(m.class.as_str(), m.name.as_str())) {
                continue;
            }
            if calls(&m.body, "RequestEnqueue")
                || owned.iter().any(|&(c, f)| c == m.class && calls(&m.body, f)) {
                owned.insert((m.class.as_str(), m.name.as_str()));
            }
        }
        if owned.len() == before {
            break;
        }
    }
    let forwarders: BTreeSet<&str> = owned.into_iter().map(|(_, name)| name).collect();
    // Godot source-generated reflection members (GetGodotMethodList, InvokeGodotClassMethod,
    // ...) name every method of the node; they are not handlers.
    let generated = |name: &str| name.contains("Godot");
    for method in parsed.methods.iter().filter(|m| m.file.starts_with("Nodes/") && !generated(&m.name)) {
        let reaches: Vec<String> = SINKS.iter().copied().chain(forwarders.iter().copied())
            .filter(|name| calls(&method.body, name)).map(str::to_string).collect();
        if !reaches.is_empty() {
            push(format!("UiHandler:{}.{}", method.class, method.name), &method.file, reaches);
        }
    }
    let mut merged: BTreeMap<String, Entry> = BTreeMap::new();
    for entry in entries {
        let slot = merged.entry(entry.id.clone()).or_insert_with(|| Entry { reaches: Vec::new(), ..entry.clone() });
        for r in entry.reaches {
            if !slot.reaches.contains(&r) {
                slot.reaches.push(r);
            }
        }
        slot.reaches.sort();
    }
    merged.into_values().collect()
}

pub fn to_json(entries: &[Entry]) -> String {
    let rows: Vec<serde_json::Value> = entries.iter().map(|e| serde_json::json!({
        "id": e.id, "file": e.file, "reaches": e.reaches })).collect();
    serde_json::to_string_pretty(&rows).unwrap() + "\n"
}

pub fn from_json(text: &str) -> Vec<Entry> {
    let rows: Vec<serde_json::Value> = serde_json::from_str(text).unwrap();
    rows.into_iter().map(|r| Entry {
        id: r["id"].as_str().unwrap().to_string(),
        file: r["file"].as_str().unwrap().to_string(),
        reaches: r["reaches"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect(),
    }).collect()
}
