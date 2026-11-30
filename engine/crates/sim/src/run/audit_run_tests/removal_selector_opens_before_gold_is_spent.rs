use super::*;

#[test]
fn removal_selector_opens_before_gold_is_spent() {
    let mut run = RunManager::new(113, RunOptions { ascension: 0, ..Default::default() });
    run.run_ctx_mut().gold = 100;
    run.enter_shop(MapPointType::Shop).unwrap();
    run.begin_shop_removal().unwrap();
    assert!(run.run_choice.is_some());
    assert_eq!(run.run_ctx().gold, 100);
}
