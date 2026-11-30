use super::*;

#[test]
fn potion_reward_at_exact_tenth_is_rare() {
    let mut run = RunManager::new(113, RunOptions::default());
    run.run_ctx_mut().rngs.rewards.inner.s = [1, 0xccd950c840000000, 2, 3];
    let potion = run.roll_potion().unwrap();
    assert_eq!(POTION_INFO[potion.index()].rarity, PotionRarity::Rare);
}
