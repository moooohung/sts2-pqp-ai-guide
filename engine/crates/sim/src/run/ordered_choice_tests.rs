use crate::identity::EventId;
use super::*;
use crate::tables::{CardId, card_info};

#[test]
fn ordered_export_retains_toggle_order_without_changing_progress_contract() {
    let mut run = RunManager::new(16000358, RunOptions::default());
    let cards = &run.run_ctx().deck;
    let options = cards.iter().take(3).map(|c| RunChoiceCard {
        instance_id: c.instance_id, card_id: c.id, source_pile: "deck",
    }).collect();
    // Construction in this unit test is not evidence of natural reachability.
    run.pending_run_choice = Some(RunCardChoice {
        wire_source: Some("test:ordered"), prompt: "Choose two", options,
        selected: vec![2, 0], free_slots: Vec::new(), min_choices: 2, max_choices: 2,
        allow_skip: false, single_select: false,
        effect: RunChoiceEffect::RemoveAndAddCard(CardId::UltimateStrike),
        resume: ChoiceResume::MapChoice, reward_cards: Vec::new(),
    });
    let before = run.observation_selector_shape();
    let mut exported = run.observation_ordered_run_choice().unwrap();
    assert_eq!(exported.selected_in_order, [2, 0]);
    assert_eq!(run.observation_progress_run_choice().unwrap().unwrap().0, [0, 2]);
    assert!(exported.can_confirm && exported.is_multi);
    assert!(!exported.allow_skip && !exported.single_select);
    assert_eq!((exported.min_choices, exported.max_choices), (2, 2));
    assert_eq!(exported.options[0].card_id, run.run_ctx().deck[0].id);
    assert!(card_info(exported.options[0].card_id, false).is_some());
    exported.selected_in_order.reverse();
    exported.options.clear();
    assert_eq!(run.observation_ordered_run_choice().unwrap().selected_in_order, [2, 0]);
    assert_eq!(before, run.observation_selector_shape());
}

#[test]
fn ordered_choice_transform_effects_follow_returned_order_not_option_order() {
    for effect in [RunChoiceEffect::TransformEventRng,
        RunChoiceEffect::TransformEventRngAndDamage(9),
        RunChoiceEffect::Transform,RunChoiceEffect::TransformUpgrade] {
        let mut run=RunManager::new(7,RunOptions::default());
        let old=run.run_ctx().deck.clone();
        run.run_ctx_mut().deck=vec![old[9].clone(),old[5].clone(),old[0].clone()];
        run.current_event=Some(EventState::new(EventId::MorphicGrove,Rng::new(91)));
        run.unported=None;
        let mut expected=run.clone();
        let ids=[old[0].instance_id,old[9].instance_id];
        // Original event/relic foreach, invoking the same per-card transform
        // once per returned selection; not an option-set enumeration.
        match effect {
            RunChoiceEffect::TransformUpgrade=>expected.apply_astrolabe_choice(&ids).unwrap(),
            RunChoiceEffect::Transform=>{
                for id in ids {expected.transform_deck_card(id).unwrap();}
            }
            _=>{
                let mut rng=expected.current_event.as_ref().unwrap().rng.clone();
                for id in ids {expected.transform_deck_card_with_rng(id,&mut rng).unwrap();}
                expected.current_event.as_mut().unwrap().rng=rng;
                if let RunChoiceEffect::TransformEventRngAndDamage(n)=effect{
                    expected.apply_event_effect(EventEffect::LoseHp(n)).unwrap();
                }
            }
        }
        run.begin_run_card_choice("test:ordered","Choose two",&[0,1,2],2,2,false,
            effect,ChoiceResume::MapChoice);
        run.resolve_run_choice(2).unwrap();
        run.resolve_run_choice(0).unwrap();
        assert_eq!(format!("{:?}",run.run_ctx()),format!("{:?}",expected.run_ctx()),"{effect:?}");
        if matches!(effect,RunChoiceEffect::TransformEventRng|RunChoiceEffect::TransformEventRngAndDamage(_)){
            assert_eq!(run.replay_event.as_ref().unwrap().rng,expected.current_event.as_ref().unwrap().rng);
        }
    }
}

#[test]
fn astrolabe_pick_after_a_deselect_transforms_in_hash_set_order() {
    // NDeckTransformSelectScreen's HashSet: pick A, B, unpick A, pick C, D enumerates C, B, D,
    // and Astrolabe transforms the returned cards in that order.
    let mut run=RunManager::new(7,RunOptions::default());
    run.unported=None;
    // Each transform excludes its original from the pool, so distinct originals make order visible.
    for id in [CardId::Anger,CardId::Headbutt,CardId::PommelStrike]{run.add_card_to_deck(id).unwrap();}
    let deck=&run.run_ctx().deck;
    // A, B, C, D are deck cards 0, 10, 11, 12 (Strike, Anger, Headbutt, Pommel Strike).
    let ids=[deck[11].instance_id,deck[10].instance_id,deck[12].instance_id];
    let click_order=[deck[10].instance_id,deck[11].instance_id,deck[12].instance_id];
    let mut expected=run.clone();
    expected.apply_astrolabe_choice(&ids).unwrap();
    let mut clicked=run.clone();
    clicked.apply_astrolabe_choice(&click_order).unwrap();
    assert_ne!(format!("{:?}",expected.run_ctx()),format!("{:?}",clicked.run_ctx()));
    run.begin_run_card_choice("relic:ASTROLABE","Choose 3 cards to transform and upgrade",
        &[0,10,11,12],3,3,false,RunChoiceEffect::TransformUpgrade,ChoiceResume::MapChoice);
    for index in [0,1,0,2,3]{run.resolve_run_choice(index).unwrap();}    assert!(run.pending_run_choice.is_none());
    assert_eq!(format!("{:?}",run.run_ctx()),format!("{:?}",expected.run_ctx()));
}

#[test]
fn deck_screen_at_its_variable_maximum_locks_the_grid_until_confirmed() {
    // Claws: NDeckTransformSelectScreen opens its preview at MaxSelect, covering the grid.
    let mut run=RunManager::new(7,RunOptions::default());
    run.unported=None;
    run.begin_run_card_choice("relic:CLAWS","Choose up to 2 cards to transform",&[0,1,2],0,2,true,
        RunChoiceEffect::TransformMaul,ChoiceResume::MapChoice);
    run.resolve_run_choice(0).unwrap();
    run.resolve_run_choice(0).unwrap();
    run.resolve_run_choice(0).unwrap();
    run.resolve_run_choice(1).unwrap();
    let choose=|run:&mut RunManager|run.available_actions().iter().filter(|a|a.kind==RunActionKind::Choose).count();
    assert_eq!(choose(&mut run),0);
    assert!(run.resolve_run_choice(0).is_err());
    assert!(run.available_actions().iter().any(|a|a.kind==RunActionKind::ConfirmChoice));
    // A generated-card grid (NSimpleCardSelectScreen) still unpicks at its maximum.
    let card=run.run_ctx().deck[0].clone();
    run.pending_run_choice.as_mut().unwrap().reward_cards=vec![card];
    assert_eq!(choose(&mut run),2);
}

#[test]
fn ordered_choice_deselect_reselect_refills_the_freed_hash_set_slot() {
    // NDeckCardSelectScreen's HashSet: unpicking 0 frees its slot and picking 0 again refills it.
    let mut run=RunManager::new(7,RunOptions::default());
    let ids=[run.run_ctx().deck[0].instance_id,run.run_ctx().deck[2].instance_id];
    run.unported=None;
    run.begin_run_card_choice("test:ordered","Duplicate two",&[0,1,2],2,3,false,
        RunChoiceEffect::Duplicate,ChoiceResume::MapChoice);
    for index in [0,2,0,0]{run.resolve_run_choice(index).unwrap();}
    assert_eq!(run.pending_run_choice.as_ref().unwrap().selected,[0,2]);
    // Give the originals distinct mutable state so append order is observable.
    run.run_ctx_mut().upgrade_deck_card(2);
    run.confirm_pending_run_choice().unwrap();
    let deck=&run.run_ctx().deck;
    let originals:Vec<_>=ids.iter().map(|id|deck.iter().find(|c|c.instance_id==*id).unwrap().upgraded).collect();
    assert_eq!(deck[deck.len()-2..].iter().map(|c|c.upgraded).collect::<Vec<_>>(),originals);
}
