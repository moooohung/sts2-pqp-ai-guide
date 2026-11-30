use sts2_sim::{combat::Combat, content::state_index, rng::Rng, run::{RunManager, RunOptions}, tables::{MonsterKind, PowerId}};

fn combat() -> Combat {
    let run = RunManager::new(7, RunOptions { ascension: 10, ..Default::default() });
    Combat::new(run.run_ctx().clone(), 1)
}

#[test]
fn tunneler_normal_starts_with_screeching_chomper_without_a_roster_draw() {
    let mut c = combat();
    let mut rng = Rng::new(12);
    c.setup_encounter("TUNNELER_NORMAL", &mut rng);
    let first = c.cr(c.enemies[0]);
    let ai = first.ai.as_ref().unwrap();
    assert_eq!((first.monster_id, ai.state_id(ai.current), rng.counter), ("CHOMPER", "SCREECH_MOVE", 0));
}
