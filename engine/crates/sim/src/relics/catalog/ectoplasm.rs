use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    gold_gain: Some(GoldGain::Prevent),
    max_energy: |_, _, _, energy| energy + 1,
    ..DEFAULT
};
