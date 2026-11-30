use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::BeforeSideTurnStart if ev.is_player_side() && combat.players[owner].turn_number <= 1 => {
            // Models/Relics/TwistedFunnel.cs:26: Owner's first participating
            // turn, HittableEnemies (not merely alive), Owner applier.
            for enemy in combat.hittable_enemies() {
                combat.apply_relic_power(enemy, PowerId::Poison, 4, Some(owner));
            }
        },
        _ => {},
    },
    ..DEFAULT
};
