use super::*;

#[test]
fn first_removal_with_membership_card_costs_37_at_a0() {
    let mut run = RunManager::new(113, RunOptions { ascension: 0, ..Default::default() });
    run.run_ctx_mut().relics.push(Relic::new(RelicId::MembershipCard));
    run.enter_shop(MapPointType::Shop).unwrap();
    assert_eq!(run.shop.removal_cost, 37);
}
