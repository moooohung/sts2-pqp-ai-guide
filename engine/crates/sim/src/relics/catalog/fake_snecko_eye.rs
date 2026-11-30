use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        Hook::BeforeCombatStart => {
            // Models/Relics/FakeSneckoEye.cs ApplyPower: Owner is target/applier.
            combat.apply_relic_power(owner, PowerId::Confused, 1, Some(owner));
        },
        _ => {},
    },
    ..DEFAULT
};
