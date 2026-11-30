//! Descriptor extractor (OBS_FINAL_DESIGN.md §2.4): every model of our id tables is lowered,
//! from the original game's code, into atoms (when/what/reads/scope tokens), live links
//! (relation + selector) and flags. Inputs: data/v2/classes.json (overrides per class),
//! census/{commands,reads}.json (tools/obs_census, Roslyn-bound), census/describe_rules.toml.
//! Unknown commands and unclassed ids are build errors (fail closed).
use std::{collections::{BTreeMap, BTreeSet}, fmt::Write, fs, path::Path};
use serde_json::{Value, json};

/// Our id tables and the C# class family each is generated from.
const KINDS: &[(&str, &str, &str)] = &[
    ("CardId", "Cards.", "card"), ("PowerId", "Powers.", "power"), ("RelicId", "Relics.", "relic"),
    ("PotionId", "Potions.", "potion"), ("MonsterKind", "Monsters.", ""), ("OrbType", "Orbs.", "orb"),
    ("EnchantmentId", "Enchantments.", ""), ("CardAffliction", "Afflictions.", ""),
];
pub const SCOPES: &[&str] = &["OwnerOnly", "Hittable", "Opponents", "Teammates", "Allies",
    "AllOpponents", "RandomOpponent", "Target", "Pet"];
pub const CONCEPTS: &[&str] = &["Power", "Orb", "Pet"];

pub struct Descriptors {
    pub registries: BTreeMap<String, Vec<String>>,
    code: String,
    snapshot: Value,
}

fn key(name: &str) -> String { name.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase() }
fn read_json(path: &Path) -> Value {
    println!("cargo:rerun-if-changed={}", path.display());
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

struct Model { atoms: BTreeSet<(String, String)>, links: BTreeSet<(String, String)>, turn_end_in_hand: bool }

pub fn generate(root: &Path, sim: &Path, registries: &BTreeMap<String, Vec<String>>) -> Descriptors {
    let classes = read_json(&sim.join("data/v2/classes.json"));
    let commands = read_json(&root.join("census/commands.json"));
    let reads = read_json(&root.join("census/reads.json"));
    let capture = read_json(&sim.join("data/v2/card.json"))["capture"].clone();
    assert_eq!(commands["capture"], capture, "census/commands.json is from another capture; rerun tools/obs_census");
    assert_eq!(reads["capture"], capture, "census/reads.json is from another capture; rerun tools/obs_census");
    let rules_path = root.join("census/describe_rules.toml");
    println!("cargo:rerun-if-changed={}", rules_path.display());
    let rules: toml::Table = fs::read_to_string(&rules_path).unwrap().parse().unwrap();
    let list = |name: &str| -> BTreeSet<String> { rules[name].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_owned()).collect() };
    let (known, ignore_classes, ignore) = (list("commands"), list("ignore_classes"), list("ignore"));
    let lowering = crate::census_rules::Lowering::new(&rules, &registries["PileKind"]);
    let table = |name: &str| -> toml::Table {
        let path = root.join("census").join(name);
        println!("cargo:rerun-if-changed={}", path.display());
        fs::read_to_string(&path).unwrap().parse().unwrap()
    };
    let census = crate::census_rules::Census::new(&table("obs_slots.toml"), &table("hidden.toml"));
    let scopes: BTreeMap<String, String> = rules["scopes"].as_table().unwrap().iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_owned())).collect();
    let modifies: BTreeMap<String, String> = rules["modifies"].as_table().unwrap().iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_owned())).collect();
    let unclassed: BTreeMap<String, String> = rules["unclassed"].as_table().unwrap().iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_owned())).collect();
    let aliases: BTreeMap<String, String> = rules["aliases"].as_table().unwrap().iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_owned())).collect();
    let class_names: Vec<&String> = classes.as_object().unwrap().keys().collect();
    let empty = serde_json::Map::new();

    // The model's own class plus its game-specific intermediate bases.
    let chain = |class: &str| -> Vec<String> {
        let mut out = vec![class.to_owned()];
        let mut current = class.to_owned();
        while let Some(base) = classes[current.as_str()]["base"].as_str() {
            if classes.get(base).is_none() || !base.contains('.') { break; }
            out.push(base.to_owned()); current = base.to_owned();
        }
        out
    };
    let index_of = |namespace: &str, class_tail: &str| -> Option<usize> {
        registries[namespace].iter().position(|n| {
            if key(n) == key(class_tail) { return true; }
            aliases.get(&format!("{namespace}.{n}")).is_some_and(|alias| {
                let tail = alias.rsplit('.').next().unwrap();
                key(tail) == key(class_tail)
                    || (namespace == "PowerId" && key(tail.strip_suffix("Power").unwrap_or(tail)) == key(class_tail))
            })
        })
    };
    let mut models: BTreeMap<(String, usize), Model> = BTreeMap::new();
    let mut missing = Vec::new();
    // A Power/Orb type argument that names no id of ours would silently drop a link: only
    // reviewed generic placeholders ([generic_args] in describe_rules.toml) may.
    let generic_args: BTreeMap<String, String> = rules.get("generic_args").and_then(|t| t.as_table()).map_or_else(BTreeMap::new,
        |t| t.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_owned())).collect());
    let generic_args: BTreeSet<&str> = generic_args.iter().map(|(arg, why)| {
        assert!(!why.trim().is_empty(), "every [generic_args] entry states why"); arg.as_str() }).collect();
    let mut unmatched = Vec::new();
    for &(namespace, prefix, suffix) in KINDS {
        for (index, member) in registries[namespace].iter().enumerate() {
            let alias = aliases.get(&format!("{namespace}.{member}"));
            // The suffix is dropped on either side: C# StampedePower is PowerId.Stampede,
            // C# Cards.Stampede is CardId.StampedeCard.
            let found = class_names.iter().find(|c| match alias {
                Some(alias) => c.as_str() == alias.as_str(),
                None => c.strip_prefix(prefix).is_some_and(|tail| {
                    let (tail, member) = (key(tail.rsplit('.').next().unwrap()), key(member));
                    tail == member || (!suffix.is_empty()
                        && (tail.strip_suffix(suffix) == Some(&member) || member.strip_suffix(suffix) == Some(&tail)))
                }),
            });
            let Some(class) = found else {
                if !unclassed.contains_key(&format!("{namespace}.{member}")) { missing.push(format!("{namespace}.{member}")); }
                continue;
            };
            let mut model = Model { atoms: BTreeSet::new(), links: BTreeSet::new(), turn_end_in_hand: false };
            for class in chain(class) {
                // when: overridden methods and boolean switches.
                for decl in classes[class.as_str()]["members"].as_array().unwrap() {
                    let decl = decl.as_str().unwrap();
                    let Some(rest) = decl.split_once(" override ").map(|(_, r)| r) else { continue };
                    // The signature only: a property body (`=> new …(…)`) is not a parameter list.
                    let rest = rest.split("=>").next().unwrap().split(['{', '=']).next().unwrap().trim_end();
                    let name = if let Some((head, _)) = rest.split_once('(') { head.rsplit(' ').next().unwrap() }
                        else if rest.starts_with("bool ") { rest[5..].split([' ', '=']).next().unwrap() } else { continue };
                    if name.is_empty() { continue; }
                    model.atoms.insert(("Hook".into(), name.to_owned()));
                    if name == "OnTurnEndInHand" { model.turn_end_in_hand = true; }
                    if let Some(kind) = modifies.get(name) { model.links.insert(("Modifies".into(), format!("Reward:{kind}"))); }
                }
                // what: effect commands, and calls into other models.
                for (member, body) in commands["classes"][class.as_str()]["members"].as_object().unwrap_or(&empty) {
                    for command in body["commands"].as_array().unwrap() {
                        let cmd = command["cmd"].as_str().unwrap();
                        let owner = cmd.split('.').next().unwrap();
                        if ignore_classes.contains(owner) || ignore.contains(cmd) { continue; }
                        assert!(known.contains(cmd), "unlowered command {cmd} in {class}.{member} ({}:{}); add it to census/describe_rules.toml",
                            commands["classes"][class.as_str()]["file"], command["line"]);
                        model.atoms.insert(("Command".into(), cmd.to_owned()));
                        for arg in command["args"].as_array().unwrap() {
                            let arg = arg.as_str().unwrap();
                            model.atoms.insert(("Command".into(), format!("{cmd}<{arg}>")));
                            match cmd {
                                "PowerCmd.Apply" => match index_of("PowerId", arg.strip_suffix("Power").unwrap_or(arg))
                                    .or_else(|| index_of("PowerId", arg)) {
                                    Some(power) => { model.links.insert(("Applies".into(), format!("Power:{power}"))); }
                                    None => if !generic_args.contains(arg) { unmatched.push(format!("{cmd}<{arg}> in {class}.{member}")); },
                                },
                                "OrbCmd.Channel" => match index_of("OrbType", arg.strip_suffix("Orb").unwrap_or(arg)) {
                                    Some(orb) => { model.links.insert(("Applies".into(), format!("Orb:{orb}"))); }
                                    None => if !generic_args.contains(arg) { unmatched.push(format!("{cmd}<{arg}> in {class}.{member}")); },
                                },
                                _ => {}
                            }
                        }
                        match cmd {
                            "OstyCmd.Summon" | "PlayerCmd.AddPet" => { model.links.insert(("Applies".into(), "Pet".into())); }
                            "CreatureCmd.GainBlock" => { model.links.insert(("Reads".into(), "Attackers".into())); }
                            "OrbCmd.EvokeNext" | "OrbCmd.EvokeLast" | "OrbCmd.Passive" => { model.links.insert(("Reads".into(), "OrbAll".into())); }
                            _ => {}
                        }
                    }
                    for call in body["calls"].as_array().unwrap() {
                        let owner = call["method"].as_str().unwrap().split('.').next().unwrap();
                        if chain(class.as_str()).iter().any(|c| c.rsplit('.').next() == Some(owner)) { continue; }
                        model.atoms.insert(("Command".into(), format!("Call<{owner}>")));
                    }
                }
                // reads, filters and scope.
                for (_, body) in reads["classes"][class.as_str()]["members"].as_object().unwrap_or(&empty) {
                    if body["owner_guard"] == true { model.atoms.insert(("Scope".into(), "OwnerOnly".into())); }
                    let mut piles = BTreeSet::new(); let mut types = BTreeSet::new(); let mut hand_query = false;
                    for constant in body["constants"].as_array().unwrap() {
                        let value = constant["value"].as_str().unwrap();
                        let (enumeration, member) = value.split_once('.').unwrap();
                        match lowering.constant(enumeration) {
                            Ok(true) => {}
                            Ok(false) => continue,
                            Err(error) => { unmatched.push(format!("{error} ({value} in {class})")); continue; }
                        }
                        if enumeration == "PileType" && let Err(error) = lowering.pile(member) {
                            unmatched.push(format!("{error} (in {class})")); continue;
                        }
                        model.atoms.insert(("Read".into(), value.to_owned()));
                        match enumeration { "PileType" => { piles.insert(member.to_owned()); }
                            "CardType" => { types.insert(member.to_owned()); } _ => {} }
                    }
                    for read in body["reads"].as_array().unwrap() {
                        if read["access"] == "write" { continue; }
                        let member = read["member"].as_str().unwrap();
                        if let Some(scope) = scopes.get(member) { model.atoms.insert(("Scope".into(), scope.clone())); }
                        match lowering.read(&census, read["ns"].as_str().unwrap(), member) {
                            Ok(true) => {}
                            Ok(false) => continue,
                            Err(error) => { unmatched.push(format!("{error} (in {class})")); continue; }
                        }
                        model.atoms.insert(("Read".into(), member.to_owned()));
                        let args: Vec<&str> = read["args"].as_array().map_or(vec![], |a| a.iter().map(|v| v.as_str().unwrap()).collect());
                        for arg in &args { model.atoms.insert(("Read".into(), format!("{member}<{arg}>"))); }
                        match member {
                            "Creature.GetPower()" | "Creature.GetPowerAmount()" | "Creature.HasPower()" | "Creature.GetPowerInstances()" =>
                                for arg in &args { match index_of("PowerId", arg.strip_suffix("Power").unwrap_or(arg))
                                    .or_else(|| index_of("PowerId", arg)) {
                                    Some(power) => { model.links.insert(("Reads".into(), format!("Power:{power}"))); }
                                    None => if !generic_args.contains(*arg) { unmatched.push(format!("{member}<{arg}> in {class}")); },
                                } },
                            "OrbQueue.Orbs" | "OrbQueue.Capacity" | "PlayerCombatState.OrbQueue" => { model.links.insert(("Reads".into(), "OrbAll".into())); }
                            "Player.Osty" | "Player.IsOstyAlive" | "Player.IsOstyMissing" | "Creature.Pets" | "PlayerCombatState.GetPet()" => {
                                model.links.insert(("Reads".into(), "Pet".into()));
                            }
                            "CardPile.Cards" | "CardPile.GetCards()" | "PileTypeExtensions.GetPile()" | "PlayerCombatState.Hand" => { hand_query = true; }
                            _ => {}
                        }
                        if member == "PlayerCombatState.Hand" { piles.insert("Hand".into()); }
                    }
                    if hand_query {
                        for pile in &piles {
                            let Some(kind) = lowering.pile(pile).unwrap() else { continue };
                            if registries["PileKind"][kind] == "Hand" {
                                if types.is_empty() { model.links.insert(("Selects".into(), "Hand:*".into())); }
                                for t in &types {
                                    let index = registries["CardType"].iter().position(|n| n == t).unwrap();
                                    model.links.insert(("Selects".into(), format!("Hand:{index}")));
                                }
                            } else { model.links.insert(("Reads".into(), format!("Pile:{kind}"))); }
                        }
                    }
                }
            }
            models.insert((namespace.to_owned(), index), model);
        }
    }
    assert!(missing.is_empty(), "ids without a model class in the capture (add to [unclassed] with a reason): {missing:?}");
    assert!(unmatched.is_empty(), "descriptor lowering inputs no reviewed rule covers (census/describe_rules.toml; \
        Power/Orb arguments: [generic_args]): {unmatched:#?}");

    // Registries: names are stable (sorted) atoms; appending keeps old tokens on game updates.
    let mut vocab: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for model in models.values() { for (family, name) in &model.atoms { vocab.entry(family.clone()).or_default().insert(name.clone()); } }
    vocab.entry("Scope".into()).or_default().extend(SCOPES.iter().map(|s| s.to_string()));
    let mut out = BTreeMap::new();
    for family in ["Hook", "Command", "Read", "Scope"] {
        out.insert(family.to_owned(), vocab.remove(family).unwrap_or_default().into_iter().collect::<Vec<_>>());
    }
    let pools: Vec<String> = ["Own", "OtherCharacter", "Colorless", "Curse", "Status", "Token", "Other"].iter().map(|s| s.to_string()).collect();
    out.insert("CardPool".into(), pools);
    out.insert("ConceptKind".into(), CONCEPTS.iter().map(|s| s.to_string()).collect());

    // Card pools: C# CardPoolModel lists, as the simulator ports them (run/card_pools.rs).
    let pool_source = fs::read_to_string(sim.join("src/run/card_pools.rs")).unwrap().replace("\r\n", "\n");
    println!("cargo:rerun-if-changed={}", sim.join("src/run/card_pools.rs").display());
    let mut pool_of: BTreeMap<String, &str> = BTreeMap::new();
    for item in syn::parse_file(&pool_source).unwrap().items {
        let syn::Item::Const(constant) = item else { continue };
        let name = constant.ident.to_string();
        let pool = match name.as_str() { "IRONCLAD" => "Ironclad", "SILENT" => "Silent", "DEFECT" => "Defect",
            "REGENT" => "Regent", "NECROBINDER" => "Necrobinder", "COLORLESS" => "Colorless", "CURSE" => "Curse",
            "STATUS" => "Status", "TOKEN" => "Token", _ => continue };
        let syn::Expr::Reference(reference) = *constant.expr else { panic!("{name} is not a slice literal") };
        let syn::Expr::Array(array) = *reference.expr else { panic!("{name} is not an array") };
        for element in array.elems {
            let syn::Expr::Lit(syn::ExprLit { lit: syn::Lit::Str(s), .. }) = element else { panic!("{name} member") };
            pool_of.entry(key(&s.value())).or_insert(pool);
        }
    }

    let mut code = String::from("// @generated by build_descriptors.rs from the original game's code.\n");
    let content = |family: &str, name: &str| -> String {
        let index = out[family].iter().position(|n| n == name).unwrap();
        format!("ContentId {{ namespace: Namespace::{family}, value: {} }}", index + 1)
    };
    let selector = |text: &str| -> String {
        let (kind, arg) = text.split_once(':').map_or((text, ""), |(k, a)| (k, a));
        match kind {
            "Power" => format!("Selector::Power({arg})"), "Orb" => format!("Selector::Orb({arg})"),
            "OrbAll" => "Selector::OrbAll".into(), "Pet" => "Selector::Pet".into(), "Attackers" => "Selector::Attackers".into(),
            "Hand" => if arg == "*" { "Selector::Hand(None)".into() } else { format!("Selector::Hand(Some({arg}))") },
            "Pile" => format!("Selector::Pile({arg})"),
            "Reward" => if arg == "*" { "Selector::Reward(None)".into() } else {
                format!("Selector::Reward(Some({}))", registries["RewardKind"].iter().position(|r| r == arg)
                    .unwrap_or_else(|| panic!("RewardKind {arg}"))) },
            other => panic!("unknown selector {other}"),
        }
    };
    let mut snapshot_models = serde_json::Map::new();
    for &(namespace, _, _) in KINDS {
        let count = registries[namespace].len();
        let name = namespace.to_ascii_uppercase();
        writeln!(code, "static ATOMS_{name}: [&[ContentId]; {count}] = [").unwrap();
        for index in 0..count {
            let atoms = models.get(&(namespace.to_owned(), index)).map(|m| m.atoms.iter()
                .map(|(f, n)| content(f, n)).collect::<Vec<_>>().join(",")).unwrap_or_default();
            writeln!(code, "&[{atoms}],").unwrap();
        }
        writeln!(code, "];\nstatic LINKS_{name}: [&[(Relation, Selector)]; {count}] = [").unwrap();
        for index in 0..count {
            let links = models.get(&(namespace.to_owned(), index)).map(|m| m.links.iter()
                .map(|(r, s)| format!("(Relation::{r}, {})", selector(s))).collect::<Vec<_>>().join(",")).unwrap_or_default();
            writeln!(code, "&[{links}],").unwrap();
        }
        writeln!(code, "];").unwrap();
        for index in 0..count {
            if let Some(model) = models.get(&(namespace.to_owned(), index)) {
                snapshot_models.insert(format!("{namespace}.{}", registries[namespace][index]), json!({
                    "atoms": model.atoms.iter().map(|(f, n)| format!("{f}::{n}")).collect::<Vec<_>>(),
                    "links": model.links.iter().map(|(r, s)| format!("{r} {s}")).collect::<Vec<_>>(),
                    "turn_end_in_hand": model.turn_end_in_hand,
                }));
            }
        }
    }
    writeln!(code, "/// Static descriptor atoms of a model token (§2.2); empty for non-model tokens.
pub fn atoms(model: ContentId) -> &'static [ContentId] {{
    let Some(index) = (model.value as usize).checked_sub(1) else {{ return &[] }};
    match model.namespace {{").unwrap();
    for &(namespace, _, _) in KINDS {
        writeln!(code, "Namespace::{namespace} => ATOMS_{}.get(index).copied().unwrap_or(&[]),", namespace.to_ascii_uppercase()).unwrap();
    }
    writeln!(code, "_ => &[], }} }}
/// Live relation links of a model token (§2.3).
pub(crate) fn links(model: ContentId) -> &'static [(Relation, Selector)] {{
    let Some(index) = (model.value as usize).checked_sub(1) else {{ return &[] }};
    match model.namespace {{").unwrap();
    for &(namespace, _, _) in KINDS {
        writeln!(code, "Namespace::{namespace} => LINKS_{}.get(index).copied().unwrap_or(&[]),", namespace.to_ascii_uppercase()).unwrap();
    }
    writeln!(code, "_ => &[], }} }}").unwrap();
    let cards = &registries["CardId"];
    writeln!(code, "static TURN_END_IN_HAND: [bool; {}] = [{}];", cards.len(), (0..cards.len())
        .map(|i| models.get(&("CardId".to_owned(), i)).is_some_and(|m| m.turn_end_in_hand).to_string()).collect::<Vec<_>>().join(",")).unwrap();
    writeln!(code, "/// Any override of CardModel.OnTurnEndInHand (G:Models/CardModel.cs:1349).
pub(crate) fn turn_end_in_hand(card: usize) -> bool {{ TURN_END_IN_HAND.get(card).copied().unwrap_or(false) }}").unwrap();
    writeln!(code, "static CARD_POOL: [Option<PoolOf>; {}] = [{}];", cards.len(), cards.iter()
        .map(|c| match pool_of.get(&key(c)) {
            Some(&("Colorless" | "Curse" | "Status" | "Token")) => format!("Some(PoolOf::{})", pool_of[&key(c)]),
            Some(character) => format!("Some(PoolOf::Character(sts2_sim::character::Character::{character}))"),
            None => "None".into(),
        }).collect::<Vec<_>>().join(",")).unwrap();
    writeln!(code, "/// The C# card pool a card belongs to (CardPoolModel lists).
pub(crate) fn card_pool(card: usize) -> Option<PoolOf> {{ CARD_POOL.get(card).copied().flatten() }}").unwrap();
    // Preview targets (§2.1): a card's `new PowerVar<XPower>(…)` CanonicalVar names the power its
    // number applies; the preview variable is the quoted first argument, else the class name
    // (the same naming crates/sim/build_card_preview.rs uses).
    let mut previews = Vec::new();
    for (index, card) in cards.iter().enumerate() {
        let Some(class) = class_names.iter().find(|c| c.strip_prefix("Cards.").is_some_and(|t| key(t) == key(card))
            || aliases.get(&format!("CardId.{card}")).is_some_and(|a| a == c.as_str())) else { continue };
        for decl in classes[class.as_str()]["members"].as_array().unwrap() {
            let decl = decl.as_str().unwrap();
            if !decl.contains("CanonicalVars") { continue; }
            for part in decl.split("new PowerVar<").skip(1) {
                let (power_class, rest) = part.split_once(">(").expect("PowerVar constructor");
                let first = rest.split([',', ')']).next().unwrap().trim();
                let name = if first.starts_with('"') { first.trim_matches('"') } else { power_class };
                let power = index_of("PowerId", power_class.strip_suffix("Power").unwrap_or(power_class))
                    .unwrap_or_else(|| panic!("unlowered preview target {power_class} on {class}"));
                previews.push(format!("({index}, {name:?}, {power})"));
            }
        }
    }
    writeln!(code, "static PREVIEW_POWERS: [(usize, &str, usize); {}] = [{}];
/// PowerId ordinal a card's preview variable applies (PowerVar<T>), if any.
pub(crate) fn preview_power(card: usize, name: &str) -> Option<usize> {{
    PREVIEW_POWERS.iter().find(|p| p.0 == card && p.1 == name).map(|p| p.2)
}}", previews.len(), previews.join(",")).unwrap();
    // The game names a model by its class (ModelId slug), so an [aliases] id whose class name
    // differs from our id is resolved from the class key, e.g. EXTRA_TURN_POWER -> PowerId.Ambergris.
    let class_aliases = aliases.iter().map(|(id, class)| {
        let (namespace, member) = id.split_once('.').unwrap();
        let index = registries[namespace].iter().position(|n| n == member)
            .unwrap_or_else(|| panic!("[aliases] {id} names no id of ours"));
        format!("({namespace:?}, {:?}, {index})", key(class.rsplit('.').next().unwrap()))
    }).collect::<Vec<_>>();
    writeln!(code, "/// [aliases] of census/describe_rules.toml: (namespace, game class key, our ordinal).
pub(crate) static CLASS_ALIASES: [(&str, &str, usize); {}] = [{}];", class_aliases.len(), class_aliases.join(",")).unwrap();

    let snapshot = json!({"capture": capture, "census_tree_sha256": reads["tree_sha256"],
        "registries": out, "models": snapshot_models});
    Descriptors { registries: out, code, snapshot }
}

pub fn emit(out: &Path, descriptors: &Descriptors) {
    fs::write(out.join("gen_descriptors.rs"), &descriptors.code).unwrap();
    let mut text = serde_json::to_string_pretty(&descriptors.snapshot).unwrap();
    text.push('\n');
    fs::write(out.join("descriptors.json"), text).unwrap();
}
