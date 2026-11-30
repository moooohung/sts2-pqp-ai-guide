use sts2_sim::{combat::Combat, content::state_index, rng::Rng, run::{RunManager, RunOptions}, tables::{MonsterKind, PowerId}};

fn combat() -> Combat {
    let run = RunManager::new(7, RunOptions { ascension: 10, ..Default::default() });
    Combat::new(run.run_ctx().clone(), 1)
}

#[test]
fn ovicopter_lay_uses_only_remaining_slots() {
    let mut c = combat();
    c.setup_encounter("OVICOPTER_NORMAL", &mut Rng::new(12));
    let parent = c.enemies[0];
    for slot in ["egg5", "egg4", "egg3", "egg2"] {
        let (cr, ai) = c.create_monster(MonsterKind::ToughEgg, 0);
        c.add_enemy_in_slot(cr, ai, Some(slot));
    }
    let lay = state_index(c.cr(parent).ai.as_ref().unwrap().def(), "LAY_EGGS_MOVE");
    let hp_rng = c.run.rngs.niche.counter;
    c.monster_move_effect(parent, lay);
    assert_eq!((c.enemies.len(), c.run.rngs.niche.counter - hp_rng), (6, 1));
}
