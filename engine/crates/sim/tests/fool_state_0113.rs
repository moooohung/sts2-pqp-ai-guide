//! Source-contract invariants, not original-DLL parity goldens.
use sts2_sim::{card, creature};
use sts2_sim::fool::{arrows::*, melody::*};

#[test]
fn arrow_lifecycle_is_owner_local_and_retrieval_waits_for_hook() {
    let mut owner = ArrowState::new(2, 2);
    let teammate = ArrowState::new(1, 2);
    let untouched = teammate.clone();
    let available = owner.arrows.iter().rposition(|a| a.status == ArrowStatus::Retrieved);
    let slot = owner.try_shoot().unwrap();
    assert_eq!(Some(slot), available);
    owner.impale(slot, 4);
    let event = owner.begin_dislodge(4);
    assert_eq!(owner.arrows[slot].status, ArrowStatus::Away);
    owner.finish_dislodge(event);
    owner.remove_if_no_arrows(4);
    assert!(owner.impaled.is_empty());
    assert!(owner.arrows.iter().all(|a| a.status == ArrowStatus::Retrieved && a.owner == 2));
    assert_eq!(teammate, untouched);
}

#[test]
fn impaled_ignores_other_dealers_and_unpowered_damage() {
    let mut state = ArrowState::new(2, 1);
    let slot = state.try_shoot().unwrap();
    state.impale(slot, 5);
    let before = state.clone();
    assert!(!state.after_damage_received(5, 1, true));
    assert!(!state.after_damage_received(5, 2, false));
    assert_eq!(state, before);
    let hits = state.impaled[0].hit_counter;
    for _ in 1..hits {
        assert!(!state.after_damage_received(5, 2, true));
    }
    assert!(state.after_damage_received(5, 2, true));
    assert_eq!(state.impaled[0].hit_counter, hits);
}

#[test]
fn impaled_counts_hits_from_cards_its_applier_owns_whoever_deals_them() {
    use sts2_sim::{combat::{Combat, Props}, run::RunManager, tables::{CardId, MonsterKind}};
    let mut c = Combat::new(RunManager::new(7, Default::default()).run_ctx().clone(), 1);
    c.add_player(80, 80, 3, 0, &[]);
    let (enemy, ai) = c.create_monster(MonsterKind::SludgeSpinner, 0);
    let enemy = c.add_enemy(enemy, ai);
    c.gain_arrow_slot(1);
    let slot = c.try_shoot_arrow(1, None).unwrap();
    c.impale_arrow(1, slot, enemy, None);
    let available = c.available_arrows(1);
    let own = c.new_card(1, CardId::StrikeFool, false).unwrap();
    let ally = c.new_card(0, CardId::StrikeIronclad, false).unwrap();
    // ImpaledPower (0.114.0) checks the source card's owner, not the dealer.
    for _ in 0..3 { c.fool_impaled_damage(1, enemy, Some(1), Props::MOVE, Some(ally)); }
    assert_eq!(c.available_arrows(1), available);
    for _ in 0..3 { c.fool_impaled_damage(1, enemy, Some(0), Props::MOVE, Some(own)); }
    assert_eq!(c.available_arrows(1), available + 1);
    assert_eq!(c.fault, None);
}

#[test]
fn an_arrow_shot_at_a_dead_target_is_retrieved_without_impaling() {
    let mut state = ArrowState::new(3, 1);
    let slot = state.try_shoot().unwrap();
    state.retrieve(slot);
    assert!(state.impaled.is_empty());
    assert_eq!(state.try_shoot(), Some(slot));
}

#[test]
fn multiple_fools_have_independent_impaled_membership() {
    let mut first = ArrowState::new(1, 2);
    let mut second = ArrowState::new(3, 1);
    for _ in 0..first.available_count() {
        let a = first.try_shoot().unwrap();
        first.impale(a, 5);
    }
    let a = second.try_shoot().unwrap();
    second.impale(a, 5);
    let second_before = second.clone();
    while first.impaled.iter().any(|p| p.target == 5 && !p.arrows.is_empty()) {
        let event = first.begin_dislodge(5);
        first.finish_dislodge(event);
    }
    first.remove_if_no_arrows(5);
    assert_eq!(second, second_before);
    assert!(first.impaled.is_empty());
}

#[test]
fn melodies_count_started_plays_and_first_play_uses_started_identity() {
    let mut history = MelodyHistory::default();
    let outer = 20;
    let nested = 21;
    let multi = MelodyTags(MelodyTags::WAH.0 | MelodyTags::CHO.0);
    history.start(outer, multi);
    history.start(nested, MelodyTags::WAH);
    assert!(history.is_first_play(outer, MelodyTags::WAH));
    assert!(!history.is_first_play(nested, MelodyTags::WAH));
    assert!(history.played(MelodyTags::CHO));
    assert!(!history.played(MelodyTags::KI));
    assert_eq!(history.melodies_this_turn(), multi.0.count_ones() as i32);
    assert_eq!(history.started_count(MelodyTags::WAH), history.started.len());
    history.reset_side_turn();
    assert_eq!(history, MelodyHistory::default());
}
