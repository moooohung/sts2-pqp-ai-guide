use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, _| match hook {
        Hook::BeforeCombatStart if combat.run.relics[r].counter < 5 => {
            // Models/Relics/EmberTea.cs:57-64: remaining combats decrease
            // once per combat; counter stores the complementary used count.
            combat.run.relics[r].counter += 1;
            combat.apply_relic_power(owner, PowerId::Strength, 2, None);
        },
        _ => {},
    },
    ..DEFAULT
};
