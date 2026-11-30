use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        Hook::BeforeCombatStart => combat.relic_gain_block_for_owner(owner, 4),
        _ => {},
    },
    ..DEFAULT
};
