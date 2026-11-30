use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        Hook::AfterCombatVictory => {
            // Models/Relics/BlackBlood.cs AfterCombatVictory: living Owner.
            if combat.cr(owner).is_alive() {
                combat.heal(owner, 12);
            }
        },
        _ => {},
    },
    ..DEFAULT
};
