use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        Hook::BeforeCombatStart => {
            // Models/Relics/DivineRight.cs:16-20, AfterRoomEntered(CombatRoom).
            combat.gain_stars(owner, 3);
        },
        _ => {},
    },
    ..DEFAULT
};
