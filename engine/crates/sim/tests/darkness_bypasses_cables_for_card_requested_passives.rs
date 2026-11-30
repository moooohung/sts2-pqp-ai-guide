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
fn darkness_bypasses_cables_for_card_requested_passives() {
    use sts2_sim::{relic::Relic, tables::RelicId};
    for (upgraded, expected) in [(false, 12), (true, 18)] {
        let mut c = combat(1);
        c.run.relics.push(Relic::new(RelicId::GoldPlatedCables));
        let k = c.new_card(0, CardId::DarknessCard, upgraded).unwrap();
        c.players[0].hand.push(k);
        c.auto_play_card(k, None, false);
        assert_eq!(c.players[0].orbs.orbs[0].val, expected);
    }
}

