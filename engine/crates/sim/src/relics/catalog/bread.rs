use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterSideTurnStart if ev.is_player_side() && combat.players[owner].turn_number == 1 => {
            // Bread.AfterSideTurnStart: participating Owner's turn one.
            combat.players[owner].energy = (combat.players[owner].energy - 2).max(0);
        },
        _ => {},
    },
    // Bread.ModifyMaxEnergy: only Owner turn one lacks the bonus.
    max_energy: |combat, _, owner, energy| if combat.players[owner].turn_number != 1 { energy + 1 } else { energy },
    ..DEFAULT
};
