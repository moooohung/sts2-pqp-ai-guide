//! On run choices and reward screens the native encoder's legal moves are the run's own
//! `available_actions`, and the run accepts every one of them (a refusal faults live training).
use std::collections::BTreeSet;
use sts2_native_obs::*;
use sts2_sim::run::{RunAction, RunActionKind, RunManager, RunOptions, RunPhase, mp::Character, native_choice_fixtures};

type Key = (String, Option<usize>, Option<usize>);
fn key(action: &RunAction) -> Key { (format!("{:?}", action.kind), action.index, action.reward_index) }
// Potion inventory moves are offered beside every screen and are not part of its selection.
fn inventory(action: &RunAction) -> bool { matches!(action.kind, RunActionKind::UsePotion | RunActionKind::DiscardPotion) }
fn in_scope(run: &RunManager) -> bool { run.native_choice().is_some() || run.phase() == RunPhase::CardReward }
fn decision(episode: u64) -> DecisionId { DecisionId { episode, generation: 0, actor: 0 } }

/// The native legal moves as run actions, without inventory moves.
fn native_moves(run: &RunManager, episode: u64) -> Vec<RunAction> {
    let mut encoder = NativeEncoder::new(); let mut obs = NativeObsV1::new();
    encoder.encode_solo(run, decision(episode), &mut obs).unwrap();
    let view = obs.view().unwrap();
    (0..view.candidate_len).filter(|&i| view.candidates.sampleable(i, view.candidate_len))
        .map(|i| NativeEncoder::solo_run_action(run, &obs, i).unwrap()).filter(|a| !inventory(a)).collect()
}

/// Checks one state and returns its native moves.
fn check(name: &str, run: &RunManager, episode: u64) -> Vec<RunAction> {
    let native = native_moves(run, episode);
    let ours: BTreeSet<Key> = native.iter().map(key).collect();
    let menu: BTreeSet<Key> = run.clone().available_actions().iter().filter(|a| !inventory(a)).map(key).collect();
    assert_eq!(ours, menu, "{name}: native legal moves differ from available_actions");
    for action in &native {
        let mut copy = run.clone();
        if let Err(error) = copy.take_action(*action) { panic!("{name}: legal {:?} refused: {error}", key(action)); }
    }
    native
}

/// A seeded random walk over native legal moves; returns how many states it checked.
fn walk(name: &str, mut run: RunManager, seed: u64, steps: usize, scoped_only: bool) -> usize {
    let mut rng = seed | 1; let mut checked = 0;
    for _ in 0..steps {
        let scoped = in_scope(&run);
        if scoped_only && !scoped { break; }
        let moves = if scoped { checked += 1; check(name, &run, seed) } else { native_moves(&run, seed) };
        if moves.is_empty() { break; }
        rng ^= rng << 13; rng ^= rng >> 7; rng ^= rng << 17;
        if run.take_action(moves[rng as usize % moves.len()]).is_err() { break; }
    }
    checked
}

#[test]
fn cook_at_two_picks_offers_only_confirm() {
    let (_, mut run) = native_choice_fixtures().into_iter().find(|(name, _)| *name == "cook").unwrap();
    for index in [0, 1] {
        let pick = *native_moves(&run, 1).iter().find(|a| a.kind == RunActionKind::Choose && a.index == Some(index)).unwrap();
        run.take_action(pick).unwrap();
    }
    let moves = native_moves(&run, 1);
    assert_eq!(moves.iter().map(|a| a.kind).collect::<Vec<_>>(), [RunActionKind::ConfirmChoice]);
    run.take_action(moves[0]).unwrap();
}

#[test]
fn run_choice_legal_moves_equal_available_actions() {
    for (name, run) in native_choice_fixtures() {
        assert!(in_scope(&run), "{name} does not open a run choice or reward screen");
        for seed in 0..48u64 { walk(name, run.clone(), 0x9e37_79b9 ^ seed, 24, true); }
    }
    let mut checked = 0;
    for character in [Character::Ironclad, Character::Silent, Character::Defect, Character::Necrobinder, Character::Regent] {
        for offset in 0..2u64 {
            let seed = 202611240000 + offset * 7 + character as u64;
            let run = RunManager::new_for_character(seed, RunOptions { hp_cheat: Some(10000),
                saved_wongo_points: Some(0), ..RunOptions::default() }, character);
            checked += walk(&format!("{character:?} {seed}"), run, seed, 1500, false);
        }
    }
    assert!(checked >= 50, "seeded runs reached only {checked} run-choice or reward states");
}
