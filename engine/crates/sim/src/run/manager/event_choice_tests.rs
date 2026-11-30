use super::*;

/// DrowningBeacon.Bottle offers a potion; Climb instead applies both ordered
/// effects (LoseMaxHp(13), Obtain(FresnelLens)) without opening a reward.
#[test]
fn drowning_beacon_routes_only_bottle_to_the_reward_screen() {
    let mut initial = review_tests::manager();
    let run = initial.run_ctx_mut();
    run.total_floor = 2;
    run.hp = 50;
    run.max_hp = 50;
    initial.current_event = crate::run::events::initialize(
        EventId::DrowningBeacon, run.rngs.seed, run.gold, 24, run.hp, run.max_hp,
    );
    initial.phase = RunPhase::Event;

    let mut bottle = initial.clone();
    let choose = |mgr: &mut RunManager, id: EventOptionId| {
        let action = mgr.available_actions().into_iter()
            .find(|a| a.event_option_id.is_some_and(|option| option.is(id))).unwrap();
        mgr.take_action(action).unwrap();
    };
    choose(&mut bottle, EventOptionId::DrowningBeaconInitialBottle);
    assert_eq!(bottle.phase(), RunPhase::CardReward);
    assert_eq!((bottle.run_ctx().hp, bottle.run_ctx().max_hp), (50, 50));
    assert!(bottle.available_actions().iter().any(|a|
        a.kind == RunActionKind::PickPotion && a.potion_id == Some(PotionId::Glowwaterpotion)));

    // PotionReward.OnSelect: Sozu's NotAllowed procurement still takes the reward.
    let mut sozu = bottle.clone();
    sozu.run_ctx_mut().relics.push(crate::relic::Relic::new(RelicId::Sozu));
    let pick = sozu.available_actions().into_iter().find(|a| a.kind == RunActionKind::PickPotion).unwrap();
    sozu.take_action(pick).unwrap();
    assert!(sozu.run_ctx().potions.iter().all(Option::is_none));
    assert!(!sozu.available_actions().iter().any(|a| a.kind == RunActionKind::PickPotion));

    let mut climb = initial;
    choose(&mut climb, EventOptionId::DrowningBeaconInitialClimb);
    assert_eq!(climb.phase(), RunPhase::MapChoice);
    assert_eq!((climb.run_ctx().hp, climb.run_ctx().max_hp), (37, 37));
    assert_eq!(climb.run_ctx().relics.last().unwrap().id, RelicId::FresnelLens);
}
