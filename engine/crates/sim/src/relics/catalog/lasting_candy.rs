use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |_, _, _, hook, _| match hook {
        // LastingCandy.BeforeCombatRewardOffered increments CombatRewardsSeen
        // only for Owner's CardReward. It has no combat-end callback.
        Hook::AfterCombatEnd => {},
        _ => {},
    },
    ..DEFAULT
};
