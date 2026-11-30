//! The descriptor extractor fails closed (census_rules.rs): an enum constant, pile or read that
//! no reviewed rule covers is an error instead of a silent skip, and the lowering the build
//! generated carries the reads the census attributes to it.
#[allow(dead_code)]
#[path = "../census_rules.rs"]
mod census_rules;
use census_rules::{Census, Class, Lowering};
use serde_json::Value;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
fn table(path: &str) -> toml::Table { std::fs::read_to_string(format!("{ROOT}/{path}")).unwrap().parse().unwrap() }
fn pile_kinds() -> Vec<String> { ["None", "Hand", "Draw", "Discard", "Exhaust", "Play"].map(str::to_owned).to_vec() }

#[test]
fn unreviewed_enums_piles_and_reads_are_errors() {
    let rules: toml::Table = r#"
        reads = ["Creature.CurrentHp"]
        filter_enums = ["CardType", "PileType"]
        [ignored_enums]
        VfxColor = "presentation"
        [piles]
        Hand = "Hand"
        Deck = "None"
        [ignored_piles]
        None = "not a pile"
        [scopes]
        "ICombatState.Enemies" = "Opponents"
    "#.parse().unwrap();
    let lowering = Lowering::new(&rules, &pile_kinds());
    assert_eq!(lowering.constant("CardType"), Ok(true));
    assert_eq!(lowering.constant("VfxColor"), Ok(false));
    assert!(lowering.constant("CardRarity").unwrap_err().contains("CardRarity"));
    assert_eq!(lowering.pile("Hand"), Ok(Some(1)));
    assert_eq!(lowering.pile("Deck"), Ok(Some(0)));
    assert_eq!(lowering.pile("None"), Ok(None));
    assert!(lowering.pile("Draw").unwrap_err().contains("PileType.Draw"));

    let slots: toml::Table = r#"
        [slots]
        "Creature.Block" = "Creature.block"
        "ValuePropExtensions.IsPoweredAttack()" = "descriptor:Read"
        "Creature.Side" = "descriptor:Scope"
        [[presentation]]
        match = '^Nodes\|'
        why = "UI"
    "#.parse().unwrap();
    let hidden: toml::Table = "[hidden]\n\"Rng.NextInt()\" = \"RNG\"".parse().unwrap();
    let census = Census::new(&slots, &hidden);
    assert_eq!(census.classify("Entities.Creatures", "Creature.Block"), Some(Class::Slot("Creature.block".into())));
    assert_eq!(lowering.read(&census, "Entities.Creatures", "Creature.CurrentHp"), Ok(true));
    assert_eq!(lowering.read(&census, "Entities.Creatures", "Creature.Block"), Ok(false));
    assert_eq!(lowering.read(&census, "Nodes", "NCombatRoom.Instance"), Ok(false));
    assert_eq!(lowering.read(&census, "Random", "Rng.NextInt()"), Ok(false));
    // Unknown to the census, or attributed by it to an atom the lowering does not make.
    assert!(lowering.read(&census, "Entities.Players", "Player.MaxEnergy").unwrap_err().contains("neither a Read atom"));
    assert!(lowering.read(&census, "ValueProps", "ValuePropExtensions.IsPoweredAttack()").unwrap_err().contains("Read atom carries"));
    assert!(lowering.read(&census, "Entities.Creatures", "Creature.Side").unwrap_err().contains("Scope atom carries"));
}

#[test]
fn the_generated_descriptors_carry_deck_pile_reads_and_value_prop_tests() {
    let descriptors: Value = serde_json::from_str(sts2_native_obs::DESCRIPTORS_JSON).unwrap();
    let models = &descriptors["models"];
    // Neow's Talisman queries the master deck (PileType.Deck): our deck pile is PileKind::None.
    let deck = format!("Reads Pile:{}", sts2_sim::combat::PileKind::None as usize);
    assert!(models["RelicId.NeowsTalisman"]["links"].as_array().unwrap().iter().any(|l| l == &Value::from(deck.as_str())),
        "{}", models["RelicId.NeowsTalisman"]);
    // Sharp scales powered attacks only (ValuePropExtensions.IsPoweredAttack, descriptor:Read in the census).
    assert!(models["EnchantmentId.Sharp"]["atoms"].as_array().unwrap().iter()
        .any(|a| a == "Read::ValuePropExtensions.IsPoweredAttack()"), "{}", models["EnchantmentId.Sharp"]);
    // The real rules load: every [piles] entry names a PileKind and every list states its reasons.
    Lowering::new(&table("census/describe_rules.toml"), &pile_kinds());
}

#[test]
fn renamed_power_application_retains_its_typed_descriptor_link() {
    let descriptors: Value = serde_json::from_str(sts2_native_obs::DESCRIPTORS_JSON).unwrap();
    let applied = format!("Applies Power:{}", sts2_sim::tables::PowerId::Ambergris.index());
    assert!(descriptors["models"]["PotionId.Ambergris"]["links"].as_array().unwrap()
        .iter().any(|link| link == &Value::from(applied.as_str())));
}
