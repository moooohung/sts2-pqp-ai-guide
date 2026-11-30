use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // Models/Relics/PrismaticGem.cs:19: owner-only energy (guard above).
    max_energy: |_, _, _, energy| energy + 1,
    ..DEFAULT
};
