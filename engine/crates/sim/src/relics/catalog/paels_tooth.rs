use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, _| match hook {
        Hook::AfterCombatEnd if combat.cr(owner).is_alive() => {
            combat.relic_paels_tooth_return_one(r);
        },
        _ => {},
    },
    ..DEFAULT
};
