use sts2_sim::{combat::Combat, content::state_index, rng::Rng, run::{RunManager, RunOptions}, tables::{MonsterKind, PowerId}};

fn combat() -> Combat {
    let run = RunManager::new(7, RunOptions { ascension: 10, ..Default::default() });
    Combat::new(run.run_ctx().clone(), 1)
}

#[test]
fn flyconid_exact_weight_boundary_selects_frail_spores() {
    let mut c = combat();
    let (cr, ai) = c.create_monster(MonsterKind::Flyconid, 0);
    let e = c.add_enemy(cr, ai);
    // First xoshiro output is 2^63; NextFloat(2) is exactly 1.0.
    c.run.rngs.monster_ai = Rng::new(0x8118_953a_4e77_95b4);
    c.roll_enemy_move(e);
    let ai = c.cr(e).ai.as_ref().unwrap();
    assert_eq!(ai.state_id(ai.current), "FRAIL_SPORES_MOVE");
}
