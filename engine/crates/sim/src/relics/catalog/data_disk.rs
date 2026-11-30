use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        Hook::BeforeCombatStart => {
            // Models/Relics/DataDisk.cs AfterRoomEntered(CombatRoom).
            combat.apply_relic_power(owner, PowerId::Focus, 1, Some(owner));
        },
        _ => {},
    },
    ..DEFAULT
};
