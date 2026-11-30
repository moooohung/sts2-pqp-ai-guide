use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // Sozu.cs:22-29: Owner-only energy (guard above).
    max_energy: |_, _, _, energy| energy + 1,
    ..DEFAULT
};
