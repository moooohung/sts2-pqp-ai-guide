use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        Hook::BeforeCombatStart => { combat.summon_byrdine(owner); },
        _ => {},
    },
    ..DEFAULT
};
