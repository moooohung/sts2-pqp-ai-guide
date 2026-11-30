use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        Hook::BeforeCombatStart => {
            // Models/Relics/SwordOfJade.cs:21 AfterRoomEntered: Owner, null applier.
            combat.apply_relic_power(owner, PowerId::Strength, 3, None);
        },
        _ => {},
    },
    ..DEFAULT
};
