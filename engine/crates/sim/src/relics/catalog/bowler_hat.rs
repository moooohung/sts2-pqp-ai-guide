use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    gold_gain: Some(GoldGain::QuarterBonus),
    ..DEFAULT
};
