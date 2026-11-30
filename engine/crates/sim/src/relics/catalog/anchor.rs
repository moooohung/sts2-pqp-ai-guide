use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        // Anchor.BeforeCombatStart: 10 Unpowered block to Owner.Creature.
        Hook::BeforeCombatStart => combat.relic_gain_block_for_owner(owner, 10),
        _ => {},
    },
    ..DEFAULT
};
