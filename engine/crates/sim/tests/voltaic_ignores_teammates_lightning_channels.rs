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
fn voltaic_ignores_teammates_lightning_channels() {
    use sts2_sim::orbs::OrbKind;
    let mut c = combat(2);
    c.channel_orb(0, OrbKind::Lightning);
    let before = c.players[1].orbs.orbs.len();
    let card = c.new_card(1, CardId::Voltaic, false).unwrap();
    c.players[1].hand.push(card);
    c.auto_play_card(card, None, false);
    assert_eq!(c.fault, None);
    assert_eq!(c.players[1].orbs.orbs.len(), before);
}

