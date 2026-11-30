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
fn hammer_time_copies_owners_forge_to_ally_once() {
    let mut c = combat(2);
    for seat in [0, 1] {
        c.apply_power_to(seat, PowerId::HammerTime, 1, Some(seat)).unwrap();
    }
    c.forge(1, 8, None);
    for seat in [1, 0] {
        let blades: Vec<_> = c.players[seat].hand.iter().map(|&k| &c.cards[k as usize])
            .filter(|card| card.id == CardId::SovereignBlade).map(|card| card.damage).collect();
        assert_eq!(blades, [Some(18)], "seat {seat}");
    }
}

