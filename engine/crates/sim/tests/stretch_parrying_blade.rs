use sts2_sim::{
    character::Character,
    combat::{Combat, Props},
    rng::Rng,
    run::{RunManager, RunOptions},
    tables::{CardId, PowerId},
};

#[test]
fn stretch_previews_and_applies_to_a_parrying_blade() {
    let mut run = RunManager::new(1, RunOptions::default()).run_ctx().clone();
    run.deck.clear();
    run.relics.clear();
    let mut c = Combat::new_for_character(run, 1, Character::Regent);
    c.setup_encounter("SLUDGE_SPINNER_WEAK", &mut Rng::new(1));
    c.start_combat();
    let enemy = c.enemies[0];
    c.cr_mut(enemy).max_hp = 100;
    c.cr_mut(enemy).hp = 100;
    c.apply_power_to(0, PowerId::Parry, 10, Some(0)).unwrap();
    c.apply_power_to(0, PowerId::Stretch, 7, Some(0)).unwrap();
    let blade = c.new_card(0, CardId::SovereignBlade, false).unwrap();
    c.players[0].hand.push(blade);
    assert_eq!(c.preview_block(10, 0, Props::MOVE, Some(blade)).unwrap(), 17);
    assert_eq!(c.power_amount(0, PowerId::Stretch), 7);
    assert_eq!(c.cr(0).block, 0);
    c.auto_play_card(blade, Some(enemy), false);
    assert_eq!(c.fault, None);
    assert_eq!(c.cr(0).block, 17);
    assert_eq!(c.power_amount(0, PowerId::Stretch), 0);
}
