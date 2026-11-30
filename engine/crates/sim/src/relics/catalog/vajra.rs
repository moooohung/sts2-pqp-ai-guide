use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        Hook::BeforeCombatStart => {
            // Models/Relics/Vajra.cs AfterRoomEntered: Owner.Creature.
            combat.apply_relic_power(owner, PowerId::Strength, 1, Some(owner));
        },
        _ => {},
    },
    ..DEFAULT
};
