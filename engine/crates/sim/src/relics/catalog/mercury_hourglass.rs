use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        Hook::AfterPlayerTurnStart => {
            // MercuryHourglass.AfterPlayerTurnStart: player == Owner;
            // relic_event's turn-start guard supplies that exact filter.
            combat.relic_damage_all_enemies_for_player(owner, 3);
        },
        _ => {},
    },
    ..DEFAULT
};
