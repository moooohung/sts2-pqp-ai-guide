use sts2_sim::{combat::Combat, content::state_index, rng::Rng, run::{RunManager, RunOptions}, tables::{MonsterKind, PowerId}};

fn combat() -> Combat {
    let run = RunManager::new(7, RunOptions { ascension: 10, ..Default::default() });
    Combat::new(run.run_ctx().clone(), 1)
}

#[test]
fn egg_hatching_preserves_the_impalers_power_instance() {
    let mut c = combat();
    c.setup_encounter("OVICOPTER_NORMAL", &mut Rng::new(12));
    let (cr, ai) = c.create_monster(MonsterKind::ToughEgg, 0);
    let e = c.add_enemy_in_slot(cr, ai, Some("egg1"));
    c.start_combat();
    c.gain_arrow_slot(0);
    let slot = c.try_shoot_arrow(0, None).unwrap();
    c.impale_arrow(0, slot, e, None);
    let power = c.find_power(e, PowerId::Impaled).unwrap();
    let hatch = state_index(c.cr(e).ai.as_ref().unwrap().def(), "HATCH_MOVE");
    c.monster_move_effect(e, hatch);
    assert_eq!(c.find_power(e, PowerId::Impaled), Some(power));
}
