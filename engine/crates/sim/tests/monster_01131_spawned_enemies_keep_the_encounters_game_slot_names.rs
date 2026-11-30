use sts2_sim::{combat::Combat, content::state_index, rng::Rng, run::{RunManager, RunOptions}, tables::{MonsterKind, PowerId}};

fn combat() -> Combat {
    let run = RunManager::new(7, RunOptions { ascension: 10, ..Default::default() });
    Combat::new(run.run_ctx().clone(), 1)
}

#[test]
fn spawned_enemies_keep_the_encounters_game_slot_names() {
    for (encounter, expected) in [
        ("KNIGHTS_ELITE", &["first", "second", "third"][..]),
        ("BOWLBUGS_NORMAL", &["first", "middle", "last"]),
        ("AXEBOTS_NORMAL", &["front"]),
        ("GREMLIN_MERC_NORMAL", &["merc"]),
        ("PHROG_PARASITE_ELITE", &["phrog"]),
        ("THE_KIN_BOSS", &["slot1", "slot2", "leaderSlot"]),
    ] {
        let mut c = combat();
        c.setup_encounter(encounter, &mut Rng::new(12));
        let slots: Vec<_> = c.enemies.iter().map(|&e| c.cr(e).slot).collect();
        assert_eq!(slots, expected.iter().copied().map(Some).collect::<Vec<_>>(), "{encounter}");
    }
}
