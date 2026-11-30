use super::*;

#[test]
fn late_solo_merchant_prunes_disallowed_relics_before_rarity_fallback() {
    let mut run = RunManager::new(113, RunOptions::default());
    run.current_act = 2;
    run.run_ctx_mut().act_index = 2;
    run.run_ctx_mut().total_floor = 43;
    for bag in &mut run.relic_bags.player[0] { bag.clear(); }
    run.relic_bags.player[0][0].push(RelicId::JuzuBracelet);
    run.enter_shop(MapPointType::Shop).unwrap();
    assert!(run.shop.relics.iter().all(|e| e.relic_id == RelicId::Circlet));
}
