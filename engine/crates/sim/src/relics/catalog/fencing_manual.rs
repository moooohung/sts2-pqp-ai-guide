use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterSideTurnStart if ev.is_player_side() && combat.players[owner].turn_number <= 1 => {
            // Models/Relics/FencingManual.cs AfterSideTurnStart: Forge(10, Owner).
            combat.forge(owner, 10, None);
        },
        _ => {},
    },
    ..DEFAULT
};
