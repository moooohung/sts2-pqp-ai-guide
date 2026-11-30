use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        // BagOfMarbles.cs BeforeSideTurnStart: participating Owner, TurnNumber <= 1.
        Hook::BeforeSideTurnStart if ev.is_player_side() && combat.players[owner].turn_number <= 1 => {
            let enemies = combat.hittable_enemies();
            for enemy in enemies {
                combat.apply_relic_power(enemy, PowerId::Vulnerable, 1, Some(owner));
            }
        },
        _ => {},
    },
    ..DEFAULT
};
