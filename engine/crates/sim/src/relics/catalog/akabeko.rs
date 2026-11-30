use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        // Akabeko.AfterSideTurnStart uses Owner's turn, not the party round.
        Hook::AfterSideTurnStart if ev.is_player_side() && combat.players[owner].turn_number <= 1 => {
            combat.apply_relic_power(owner, PowerId::Vigor, 8, Some(owner));
        },
        _ => {},
    },
    ..DEFAULT
};
