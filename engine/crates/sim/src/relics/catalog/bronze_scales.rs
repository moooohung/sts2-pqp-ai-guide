use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        Hook::BeforeCombatStart => {
            // BronzeScales.AfterRoomEntered(CombatRoom): Owner.Creature Thorns 3.
            combat.apply_relic_power(owner, PowerId::Thorns, 3, Some(owner));
        },
        _ => {},
    },
    ..DEFAULT
};
