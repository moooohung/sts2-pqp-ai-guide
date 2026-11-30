use super::*;

#[test]
fn treasure_roll_at_exact_uncommon_ceiling_selects_rare_bag() {
    let mut run = RunManager::new(113, RunOptions::default());
    run.relic_bags.shared[1] = vec![RelicId::Kunai];
    run.relic_bags.shared[2] = vec![RelicId::WhiteBeastStatue];
    run.run_ctx_mut().rngs.treasure_room.inner.s = [1, 0xcd31440a00000000, 2, 3];
    assert_eq!(run.pull_shared_treasure_relic(), RelicId::WhiteBeastStatue);
}
