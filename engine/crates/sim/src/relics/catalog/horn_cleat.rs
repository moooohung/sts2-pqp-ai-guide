use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterBlockCleared => {
            // HornCleat.AfterBlockCleared: creature == Owner.Creature.
            if matches!(ev, Ev::Creature(c) if c == owner) && combat.players[owner].turn_number == 2 {
                combat.relic_gain_block_for_owner(owner, 14);
            }
        },
        _ => {},
    },
    ..DEFAULT
};
