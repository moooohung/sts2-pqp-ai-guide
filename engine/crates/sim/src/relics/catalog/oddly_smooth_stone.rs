use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        Hook::BeforeCombatStart => {
            // OddlySmoothStone.AfterRoomEntered(CombatRoom): Owner Dexterity 1.
            combat.apply_relic_power(owner, PowerId::Dexterity, 1, Some(owner));
        },
        _ => {},
    },
    ..DEFAULT
};
