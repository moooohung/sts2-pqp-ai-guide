use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_combat_end: Some(|combat, p, owner| {
        // ForbiddenGrimoirePower.AfterCombatEnd: one owned CardRemovalReward
        // per Amount, at this listener's position, not an immediate deck mutation.
        for _ in 0..combat.powers[p as usize].amount {
            combat.end_rewards.push(EndReward::CardRemoval { owner });
        }
    }),
    ..DEFAULT
};
