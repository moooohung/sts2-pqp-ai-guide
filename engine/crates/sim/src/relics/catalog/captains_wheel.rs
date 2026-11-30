use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterBlockCleared => {
            // CaptainsWheel.cs AfterBlockCleared: owner TurnNumber == 3.
            if matches!(ev, Ev::Creature(c) if c == owner) && combat.players[owner].turn_number == 3 {
                combat.relic_gain_block_for_owner(owner, 18);
            }
        },
        _ => {},
    },
    ..DEFAULT
};
