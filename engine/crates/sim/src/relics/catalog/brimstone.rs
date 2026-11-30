use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterSideTurnStart if ev.is_player_side() => {
            // Brimstone.AfterSideTurnStart: Owner applies self Strength;
            // opposing living creatures receive Strength with null applier.
            combat.apply_relic_power(owner, PowerId::Strength, 2, Some(owner));
            for e in combat.alive_enemies() {
                // Bypass apply_power_from's legacy local-player fallback:
                // C# explicitly passes null for BOTH applier and source.
                combat.creature_apply_power(e, PowerId::Strength, 1, None, None, false, false);
            }
        },
        _ => {},
    },
    ..DEFAULT
};
