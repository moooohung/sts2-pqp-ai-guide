use sts2_sim::{
    character::Character,
    combat::Combat,
    run::{RunManager, RunOptions},
    tables::card_info,
};

/// 0.114.0 FoolCardPool has 91 cards: 3 Basic, 2 Ancient and 6 multiplayer-only ones
/// are never generated solo, Twin Shot and Optimism joined, Rapid Shot left, and Mythic
/// Form lost its CanBeGeneratedInCombat override.
#[test]
fn solo_fool_combat_generation_draws_from_the_0114_pool() {
    let run = RunManager::new(1, RunOptions::default()).run_ctx().clone();
    let mut c = Combat::new_for_character(run, 1, Character::Fool);
    let owner = 0;
    c.set_character_pool(owner, Character::Fool).unwrap();
    let cards = c.generate_character_cards(owner, None, None, 128, true);
    assert!(c.fault.is_none());
    let entries: Vec<_> = cards.iter().map(|&k| card_info(c.cards[k as usize].id, false).unwrap().entry).collect();
    assert_eq!(entries.len(), 80);
    for present in ["TWIN_SHOT", "OPTIMISM", "MYTHIC_FORM"] {
        assert!(entries.contains(&present), "{present} missing");
    }
    for absent in ["RAPID_SHOT", "STRIKE_FOOL", "ENRAPTURE"] {
        assert!(!entries.contains(&absent), "{absent} generated");
    }
}
