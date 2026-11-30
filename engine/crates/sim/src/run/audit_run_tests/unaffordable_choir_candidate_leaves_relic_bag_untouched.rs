use super::*;

#[test]
fn unaffordable_choir_candidate_leaves_relic_bag_untouched() {
    let mut run = RunManager::new(113, RunOptions::default());
    run.run_ctx_mut().gold = 148;
    run.run_ctx_mut().total_floor = 43;
    run.acts[0].rooms.events = vec![EventId::LuminousChoir, EventId::RoomFullOfCheese];
    run.acts[0].event_cursor = 0;
    run.relic_bags.player[0][2] = vec![RelicId::OldCoin];
    run.enter_event_room(false).unwrap();
    assert_eq!(run.current_event.as_ref().unwrap().id, EventId::RoomFullOfCheese);
    assert_eq!(run.relic_bags.player[0][2], vec![RelicId::OldCoin]);
}
