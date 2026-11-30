use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::BeforeCombatStart => {
            // Models/Relics/PhylacteryUnbound.cs:32: Owner, relic summon source.
            combat.summon_osty(owner, 5);
        },
        Hook::AfterSideTurnStart if ev.is_player_side() => {
            // Models/Relics/PhylacteryUnbound.cs:37: participating Owner.
            combat.summon_osty(owner, 2);
        },
        _ => {},
    },
    ..DEFAULT
};
