use sts2_sim::{combat::Combat, rng::Rng, run::{RunManager, RunOptions}, tables::{CardId, PowerId}};

#[test]
fn stratagem_pick_after_a_deselect_refills_the_freed_hash_set_slot() {
    // NCombatPileCardSelectScreen's HashSet: A, B, unpick A, pick C returns C, B.
    for owner in 0..4 {
        let mut run = RunManager::new(1, RunOptions::default()).run_ctx().clone();
        run.deck.clear();
        let mut c = Combat::new(run, 1);
        for _ in 1..4 { c.add_player(50, 50, 3, 0, &[]); }
        c.setup_encounter("SLUDGE_SPINNER_WEAK", &mut Rng::new(1));
        c.start_combat();
        for _ in 0..4 {
            let k = c.new_card(owner, CardId::DefendIronclad, false).unwrap();
            c.players[owner].discard.push(k);
        }
        c.apply_power_to(owner, PowerId::Stratagem, 2, Some(owner));
        c.shuffle_if_needed(owner);
        let options = c.choice_options.clone();
        for i in [0, 1, 0, 2] { assert!(c.resolve_pending_choice(Some(i))); }
        assert!(c.resolve_pending_choice(None));
        assert_eq!(c.fault, None);
        assert_eq!(c.players[owner].hand.as_slice(), &[options[2], options[1]]);
    }
}
