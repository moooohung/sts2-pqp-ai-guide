use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        Hook::BeforeCombatStart => {
            // Gorget.AfterRoomEntered(CombatRoom): Plating 4 on Owner.
            combat.apply_relic_power(owner, PowerId::Plating, 4, Some(owner));
        },
        _ => {},
    },
    ..DEFAULT
};
