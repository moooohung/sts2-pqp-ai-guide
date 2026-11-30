use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    discard: |combat, owner| combat.relic_gain_block_for_owner(owner, 3),
    ..DEFAULT
};
