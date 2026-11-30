use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    should_clear_block: |_, owner, creature| if creature == owner { Some(false) } else { None },
    after_preventing_clear: |c, owner, creature| {
        // SturdyClamp.cs AfterPreventingBlockClear: only this preventer's Owner,
        // retain at most 10, never grant block to an owner with less.
        if creature == owner {
            c.cr_mut(owner).block = c.cr(owner).block.min(10);
        }
    },
    ..DEFAULT
};
