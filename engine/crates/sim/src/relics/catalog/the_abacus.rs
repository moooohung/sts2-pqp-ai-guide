use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    shuffle: Some(|combat, _, owner| combat.relic_gain_block_for_owner(owner, 6)),
    ..DEFAULT
};
