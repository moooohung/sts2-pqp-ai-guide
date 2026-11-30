use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterSideTurnStart if ev.is_player_side() && combat.players[owner].turn_number <= 1 => {
            // DivineDestiny.cs AfterSideTurnStart: participating Owner only.
            combat.gain_stars(owner, 7);
        },
        _ => {},
    },
    ..DEFAULT
};
