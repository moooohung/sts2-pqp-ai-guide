use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterTurnEnd if ev.is_player_side() => {
            // LunarPastry.AfterSideTurnEnd: participants contains Owner;
            // relic_event's participation guard also excludes extra turns.
            combat.gain_stars(owner, 1);
        },
        _ => {},
    },
    ..DEFAULT
};
