use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        // Models/Relics/VeryHotCocoa.cs:21: Owner's first participating turn.
        Hook::AfterSideTurnStart if ev.is_player_side() && combat.players[owner].turn_number <= 1 => {
            combat.relic_gain_energy_for_owner(owner, 4);
        },
        _ => {},
    },
    ..DEFAULT
};
