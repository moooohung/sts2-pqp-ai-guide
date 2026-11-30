use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    after_doom: Some(|c, owner, doomed| {
        // DoomPower.DoomKill passes its original list after Kill. BookRepairKnife
        // checks enemy side and Fatal eligibility then, not whether death persisted.
        let count = doomed.iter().filter(|&&target|
            c.cr(target).side == Side::Enemy && c.should_owner_death_trigger_fatal(target)).count() as i32;
        if count > 0 { c.heal(owner, 3 * count); }
    }),
    ..DEFAULT
};
