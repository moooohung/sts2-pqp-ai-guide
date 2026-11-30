use super::*;

#[test]
fn glory_lantern_key_replaces_the_drawn_event_with_repy() {
    let mut run = RunManager::new(113, RunOptions::default());
    run.current_act = 2;
    run.run_ctx_mut().act_index = 2;
    run.add_card_to_deck(CardId::LanternKey).unwrap();
    run.acts[2].rooms.events = vec![EventId::WaterfallOfObviousSecrets];
    run.acts[2].event_cursor = 0;
    run.enter_event_room(false).unwrap();
    assert_eq!(run.current_event.as_ref().unwrap().id, EventId::WarHistorianRepy);
    assert_eq!(run.acts[2].event_cursor, 1);
    assert!(!run.visited_event_ids.contains(&EventId::WaterfallOfObviousSecrets));
}

#[test]
fn solo_repy_second_key_offers_the_other_unlock_then_removes_every_key() {
    let mut run = RunManager::new(113, RunOptions::default());
    run.current_act = 2;
    run.run_ctx_mut().act_index = 2;
    run.add_card_to_deck(CardId::LanternKey).unwrap();
    run.add_card_to_deck(CardId::LanternKey).unwrap();
    run.add_card_to_deck(CardId::LanternKey).unwrap();
    run.acts[2].rooms.events = vec![EventId::WaterfallOfObviousSecrets];
    run.enter_event_room(false).unwrap();
    run.phase = RunPhase::Event;
    let keys = |run: &RunManager| run.run_ctx().deck.iter().filter(|c| c.id == CardId::LanternKey).count();
    run.take_event_choice("unlock_cage").unwrap();
    assert_eq!((keys(&run), run.phase), (2, RunPhase::Event));
    assert!(run.run_ctx().relics.iter().any(|r| r.id == RelicId::HistoryCourse));
    run.take_event_choice("unlock_chest").unwrap();
    assert_eq!((keys(&run), run.phase), (0, RunPhase::CardReward));
    let kinds: Vec<_> = run.reward.items.iter().map(|item| match item.kind {
        RewardItemKind::Potion(_) => 'p', RewardItemKind::Relic(_) => 'r', _ => '?' }).collect();
    assert_eq!(kinds, ['p', 'p', 'r', 'r']);
    assert!(run.current_event.is_none());
}
