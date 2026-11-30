use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // C# RoyaltiesPower.AfterCombatEnd: room.AddExtraReward(GoldReward(Amount)).
    after_combat_end: Some(|combat, p, owner| {
        let amount = combat.powers[p as usize].amount.max(0);
        if owner == PLAYER {
            combat.run.extra_gold_reward += amount;
        } else {
            combat.players[owner].extra_gold_reward += amount;
        }
        combat.end_rewards.push(EndReward::Gold { owner, amount });
    }),
    ..DEFAULT
};
