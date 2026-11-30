use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterSideTurnStart if ev.is_player_side() && combat.players[owner].turn_number <= 1 => {
            // Models/Relics/RunicCapacitor.cs:18: Owner's slots, not global round.
            combat.add_orb_slots(owner, 3);
        },
        _ => {},
    },
    ..DEFAULT
};
