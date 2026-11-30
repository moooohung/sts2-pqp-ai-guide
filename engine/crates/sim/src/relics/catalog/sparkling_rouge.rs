use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterBlockCleared => {
            if matches!(ev, Ev::Creature(c) if c == owner) && combat.players[owner].turn_number == 3 {
                combat.apply_relic_power(owner, PowerId::Strength, 1, Some(owner));
                combat.apply_relic_power(owner, PowerId::Dexterity, 1, Some(owner));
            }
        },
        _ => {},
    },
    ..DEFAULT
};
