use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        // RingingTriangle.cs:16 AfterRoomEntered(CombatRoom): RetainHand on Owner.
        Hook::BeforeCombatStart => {
            combat.apply_relic_power(owner, PowerId::RetainHand, 1, Some(owner));
        },
        _ => {},
    },
    ..DEFAULT
};
