use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    potion_used: Some(|combat, r, user| {
        if combat.run.relics[r].owner == user {
            combat.apply_relic_power(user, PowerId::ReptileTrinket, 3, Some(user));
        }
    }),
    ..DEFAULT
};
