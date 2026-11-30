use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterSideTurnStart if ev.is_player_side() && combat.players[owner].turn_number == 2 => {
            combat.relic_gain_energy_for_owner(owner, 2);
        },
        _ => {},
    },
    ..DEFAULT
};
