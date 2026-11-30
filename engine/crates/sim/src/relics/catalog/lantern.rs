use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterSideTurnStart if ev.is_player_side() && combat.players[owner].turn_number <= 1 => {
            combat.relic_gain_energy_for_owner(owner, 1);
        },
        _ => {},
    },
    ..DEFAULT
};
