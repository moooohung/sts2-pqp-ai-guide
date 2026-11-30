use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        Hook::AfterPlayerTurnStartLate if combat.round == 1 => {
            combat.heal(owner, 2);
        },
        _ => {},
    },
    ..DEFAULT
};
