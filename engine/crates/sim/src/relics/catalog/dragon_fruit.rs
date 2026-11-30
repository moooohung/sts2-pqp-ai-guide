use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    after_gold: Some(|c, owner| c.gain_max_hp_for_relic(owner, 1)),
    ..DEFAULT
};
