use sts2_native_obs::*;
use sts2_sim::{
    run::{RunManager, RunOptions, RunPhase, RunActionKind},
    tables::RelicId,
};

/// Walks `seed` to the Act 2 Ancient (floor 18): combats debug-won, rewards skipped,
/// otherwise the first offered action. None when the run ends first.
fn walk_to_floor_18(seed: u64) -> Option<RunManager> {
    let mut run = RunManager::new(seed, RunOptions { ascension: 10, ..RunOptions::default() });
    for _ in 0..2000 {
        if run.run_ctx().total_floor == 18 && run.phase() == RunPhase::Event { return Some(run); }
        if run.phase() == RunPhase::RunOver { return None; }
        if run.phase() == RunPhase::Combat { run.debug_win_combat().ok()?; continue; }
        let actions = run.available_actions();
        let action = actions.iter().find(|a| matches!(a.kind, RunActionKind::SkipRewards
            | RunActionKind::Skip | RunActionKind::LeaveShop)).or_else(|| actions.first())?.clone();
        run.take_action(action).ok()?;
    }
    None
}

#[test]
fn pael_pickup_selectors_retain_the_event_until_the_run_can_continue() {
    // 0.113 seeds whose Act 2 Ancient is Pael offering PaelsTooth / PaelsGrowth as relic_2.
    // (The main-37a12fb3 slot journals this replaced were recorded on the 0.111 simulator's
    // RNG and no longer reach Pael.) No state or inventory injection.
    for seed in [20400004u64, 20400027] {
        let mut run = walk_to_floor_18(seed).expect("seeded walk reaches the Act 2 Ancient");
        assert_eq!(run.current_event_id(), Some("PAEL"), "{seed}");
        let relic = run.observation_ancient_relic("relic_2");
        assert!(matches!(relic, Some(RelicId::PaelsGrowth | RelicId::PaelsTooth)), "{seed}");
        let mut encoder = NativeEncoder::new();
        let mut obs = Box::new(NativeObsV1::new());
        let mut current = DecisionId { episode: seed, generation: 0, actor: 0 };
        encoder.encode_solo(&run, current, &mut obs).unwrap();
        // The relic_2 option is the EventChoice whose dispatch obtains that relic.
        let view = obs.view().unwrap();
        let slot = (0..view.candidate_len).find(|&slot| view.candidates.sampleable(slot, view.candidate_len)
            && obs.binding(slot, current, 1).unwrap().command
                == Command::Solo(SoloCommand::EventChoice { option: EventOptionId::PaelPageNameRelicIdEntry })
            && {
                let (mut probe, mut decision) = (run.clone(), current);
                let mut probe_encoder = NativeEncoder::new();
                let mut probe_obs = Box::new(NativeObsV1::new());
                probe_encoder.encode_solo(&probe, decision, &mut probe_obs).unwrap();
                probe_encoder.dispatch_solo(&mut probe, &mut decision, &mut probe_obs, slot).unwrap();
                probe.run_ctx().relics.iter().any(|r| Some(r.id) == relic)
            }).expect("relic_2 option");
        encoder.dispatch_solo(&mut run, &mut current, &mut obs, slot).unwrap();
        pael_pickup_continues(seed, run, encoder, obs, current, relic);
    }
}

fn pael_pickup_continues(seed: u64, mut run: RunManager, mut encoder: NativeEncoder,
    mut obs: Box<NativeObsV1>, mut current: DecisionId, relic: Option<RelicId>) {
    {
        // C# awaits the pickup's deck selection inside AncientEventModel.RelicOption.
        // Publishing that event-local selector must preserve its parent identity.
        encoder.encode_solo(&run, current, &mut obs).unwrap();
        assert_eq!(run.phase(), RunPhase::Event);
        assert_eq!(run.current_event_id(), Some("PAEL"));
        let before = run.run_ctx().deck.len();
        let mut selected = 0;
        while run.phase() == RunPhase::Event && selected < 5 {
            let view = obs.view().unwrap();
            let slot = (0..view.candidate_len).find(|&index| {
                view.candidates.sampleable(index, view.candidate_len)
                    && view.candidates.flags[index] & Flag::Selected.bit() == 0
                    && obs.binding(index, current, 1).is_ok_and(|binding|
                        matches!(binding.command, Command::Solo(SoloCommand::Choose { .. })))
            }).unwrap();
            encoder.dispatch_solo(&mut run, &mut current, &mut obs, slot).unwrap();
            selected += 1;
            encoder.encode_solo(&run, current, &mut obs).unwrap();
        }
        assert_eq!(run.phase(), RunPhase::MapChoice, "{seed}");
        assert!(run.current_event_id().is_none());
        assert!(run.native_fault().is_none());
        match relic.unwrap() {
            RelicId::PaelsTooth => {
                assert_eq!(selected, 5);
                assert_eq!(run.run_ctx().deck.len(), before - 5);
                assert_eq!(run.run_ctx().paels_tooth_cards.len(), 5);
            }
            RelicId::PaelsGrowth => {
                assert_eq!(selected, 1);
                assert!(run.run_ctx().deck.iter().any(|card| card.enchantments.iter()
                    .any(|(id, amount)| id.name() == "Clone" && *amount == 4)));
            }
            _ => unreachable!(),
        }
        let view = obs.view().unwrap();
        let slot = (0..view.candidate_len).find(|&index|
            view.candidates.sampleable(index, view.candidate_len)
                && obs.binding(index, current, 1).is_ok_and(|binding|
                    matches!(binding.command, Command::Solo(SoloCommand::Move { .. })))).unwrap();
        encoder.dispatch_solo(&mut run, &mut current, &mut obs, slot).unwrap();
        encoder.encode_solo(&run, current, &mut obs).unwrap();
        assert!(run.run_ctx().total_floor > 18, "{seed}");
        println!("{seed}: selector completed ({selected} cards), continued to floor {}", run.run_ctx().total_floor);
    }
}
