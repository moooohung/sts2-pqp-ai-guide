use super::*;

#[test]
fn purchasing_membership_reprices_current_removal() {
    let mut run = RunManager::new(113, RunOptions { ascension: 6, ..Default::default() });
    run.run_ctx_mut().gold = 1000;
    run.relic_bags.player[0][3] = vec![RelicId::MembershipCard];
    run.enter_shop(MapPointType::Shop).unwrap();
    let index = run.shop.relics.iter().position(|e| e.relic_id == RelicId::MembershipCard).unwrap();
    run.buy_shop_relic(index).unwrap();
    assert_eq!(run.shop.removal_cost, 50);
}
