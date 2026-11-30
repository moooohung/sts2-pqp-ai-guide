use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        Hook::BeforeCombatStart => {
            let _source = crate::between::relic_source(owner, "BOUND_PHYLACTERY");
            // Models/Relics/BoundPhylactery.cs BeforeCombatStart -> SummonPet.
            combat.summon_osty(owner, 1);
        },
        Hook::AfterEnergyResetLate if combat.players[owner].turn_number != 1 => {
            let _source = crate::between::relic_source(owner, "BOUND_PHYLACTERY");
            // AfterEnergyResetLate guards player == Owner (dispatch above).
            combat.summon_osty(owner, 1);
        },
        _ => {},
    },
    ..DEFAULT
};
