use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, _| match hook {
        Hook::BeforeCombatStart if combat.run.relics[r].counter > 0 => {
            // Girya.AfterRoomEntered(CombatRoom): Owner gains saved TimesLifted.
            combat.apply_relic_power(owner, PowerId::Strength, combat.run.relics[r].counter, Some(owner));
        },
        _ => {},
    },
    ..DEFAULT
};
