use sts2_sim::{combat::Combat, content::state_index, rng::Rng, run::{RunManager, RunOptions}, tables::{MonsterKind, PowerId}};

fn combat() -> Combat {
    let run = RunManager::new(7, RunOptions { ascension: 10, ..Default::default() });
    Combat::new(run.run_ctx().clone(), 1)
}

#[test]
fn mysterious_knight_inherits_deadly_ram_and_flail() {
    for (state, expected_loss) in [("RAM_MOVE", 23), ("FLAIL_MOVE", 32)] {
        let mut c = combat();
        c.setup_encounter("MYSTERIOUS_KNIGHT_EVENT_ENCOUNTER", &mut Rng::new(12));
        c.start_combat();
        let e = c.enemies[0];
        let mv = state_index(c.cr(e).ai.as_ref().unwrap().def(), state);
        let before = c.cr(0).hp;
        c.monster_move_effect(e, mv);
        assert_eq!(before - c.cr(0).hp, expected_loss, "{state}");
    }
}
