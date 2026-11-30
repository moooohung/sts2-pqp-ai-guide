use super::*;

#[test]
fn multiplayer_splash_can_offer_outrage() {
    use sts2_sim::character::Character;
    // The offer depends on every character pool's contents, so search generation seeds.
    let offers_outrage = (0..2000).any(|seed| {
        let run = RunManager::new(1, RunOptions::default()).run_ctx().clone();
        let mut c = Combat::new(run, 1);
        c.add_player(50, 50, 3, 0, &[]);
        c.setup_encounter("SLUDGE_SPINNER_WEAK", &mut Rng::new(1));
        c.set_character_pool(0, Character::Silent).unwrap();
        c.players[0].character = Some(Character::Silent);
        c.run.all_cards_unlocked = Some(true);
        c.run.rngs.combat_card_generation = Rng::new(seed);
        let k = c.new_card(0, CardId::Splash, false).unwrap();
        c.play_card_effect(k, None);
        assert_eq!(c.fault, None);
        c.choice_options.iter().any(|&q| c.cards[q as usize].id == CardId::Outrage)
    });
    assert!(offers_outrage);
}
