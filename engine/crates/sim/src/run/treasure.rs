//! Original-game treasure and encounter gold arithmetic.

use crate::combat::RunCtx;
use crate::tables::*;

/// Exact decimal multiplication by 0.75m, then C# truncation to integer.
pub(super) fn poverty_gold(amount: i32, ascension: i32) -> i32 {
    if ascension >= 3 { (i64::from(amount) * 3 / 4) as i32 } else { amount }
}

pub(super) fn encounter_gold_bounds(room: RoomType, ascension: i32) -> (i32, i32) {
    let (low, high) = match room {
        RoomType::Monster => (10, 20),
        RoomType::Elite => (35, 45),
        RoomType::Boss => (100, 100),
        _ => (0, 0),
    };
    (poverty_gold(low, ascension), poverty_gold(high, ascension))
}

pub(super) fn should_generate(run: &RunCtx) -> bool {
    run.owned_relics(crate::combat::PLAYER)
        .find(|r| r.id == RelicId::SilverCrucible)
        .is_none_or(|r| r.counter2 > 1)
}

pub(super) fn chest_gold(run: &mut RunCtx, relic_id: RelicId) -> i32 {
    if relic_id == RelicId::CursedPearl {
        return 0;
    }
    let rolled = run.rngs.rewards.next_int_exclusive(42, 53) as i32;
    let gold = poverty_gold(rolled, run.ascension);
    gain_gold(run, gold)
}

/// PlayerCmd.cs:107-132 applies ModifyGoldGained before the final truncation.
pub(super) fn gain_gold(run: &mut RunCtx, amount: i32) -> i32 {
    run.gain_run_gold(amount)
}

#[cfg(test)]
mod port_0113_tests {
    use super::*;

    #[test]
    fn encounter_and_chest_poverty_truncate_decimal_before_reward_rolls() {
        // EncounterModel.Min/MaxGoldReward; OneOffSynchronizer.DoTreasureRoomRewards.
        for ascension in 0..=10 {
            let poverty = ascension >= 3;
            assert_eq!(encounter_gold_bounds(RoomType::Monster, ascension),
                if poverty { (7, 15) } else { (10, 20) });
            assert_eq!(encounter_gold_bounds(RoomType::Elite, ascension),
                if poverty { (26, 33) } else { (35, 45) });
            assert_eq!(encounter_gold_bounds(RoomType::Boss, ascension),
                if poverty { (75, 75) } else { (100, 100) });
            for gold in 42..53 {
                let result = poverty_gold(gold, ascension);
                if poverty {
                    assert!(result * 4 <= gold * 3 && (result + 1) * 4 > gold * 3);
                } else {
                    assert_eq!(result, gold);
                }
            }
        }
    }
}
