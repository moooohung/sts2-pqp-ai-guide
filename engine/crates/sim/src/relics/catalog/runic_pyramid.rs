use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // Models/Relics/RunicPyramid.cs:10: player == Owner (guard above).
    should_flush: |_| Some(false),
    ..DEFAULT
};
