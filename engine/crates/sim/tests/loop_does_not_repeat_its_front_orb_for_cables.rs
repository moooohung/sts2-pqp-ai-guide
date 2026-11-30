use sts2_sim::{
    combat::Combat,
    rng::Rng,
    run::{RunManager, RunOptions},
    tables::{CardId, PowerId},
};

fn combat(players: usize) -> Combat {
    let mut run = RunManager::new(1, RunOptions::default()).run_ctx().clone();
    run.deck.clear();
    run.relics.clear();
    let mut c = Combat::new(run, 1);
    for _ in 1..players {
        c.add_player(50, 50, 3, 0, &[]);
    }
    c.setup_encounter("SLUDGE_SPINNER_WEAK", &mut Rng::new(1));
    c.start_combat();
    c
}

#[test]
fn loop_does_not_repeat_its_front_orb_for_cables() {
    use sts2_sim::{orbs::OrbKind, relic::Relic, tables::RelicId};
    let mut c = combat(1);
    c.run.relics.push(Relic::new(RelicId::GoldPlatedCables));
    c.channel_orb(0, OrbKind::Dark);
    c.trigger_first_orb_passive(0);
    assert_eq!(c.players[0].orbs.orbs[0].val, 12);
}

