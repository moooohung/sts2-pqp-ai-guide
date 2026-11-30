use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        // StoneCalendar.cs BeforeSideTurnEnd: participating Owner's seventh
        // turn, NOT the shared round number (extra turns advance only turns).
        Hook::BeforeTurnEnd if ev.is_player_side() && combat.players[owner].turn_number == 7 => {
            combat.relic_damage_all_enemies_for_player(owner, 52);
        },
        _ => {},
    },
    ..DEFAULT
};
