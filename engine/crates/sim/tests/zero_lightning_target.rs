use sts2_sim::{combat::Combat, orbs::OrbKind, rng::Rng, run::{RunManager, RunOptions}, tables::PowerId};

#[test]
fn zero_lightning_evoke_selects_a_target_for_thunder() {
    let mut run = RunManager::new(1, RunOptions::default()).run_ctx().clone();
    run.deck.clear();
    run.relics.clear();
    let mut c = Combat::new(run, 1);
    c.setup_encounter("SLUDGE_SPINNER_WEAK", &mut Rng::new(1));
    c.start_combat();
    c.channel_orb(0, OrbKind::Lightning);
    c.apply_power_to(0, PowerId::Focus, -8, Some(0)).unwrap();
    c.apply_power_to(0, PowerId::Thunder, 3, Some(0)).unwrap();
    let target = c.enemies[0];
    let before = c.cr(target).hp;
    let mut expected_rng = c.run.rngs.combat_targets.clone();
    expected_rng.choice_index(1);
    c.evoke_front_orb(0);
    assert_eq!(c.run.rngs.combat_targets, expected_rng);
    assert_eq!(before - c.cr(target).hp, 3);
}
