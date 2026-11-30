use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        Hook::BeforeCombatStart => {
            // Models/Relics/DelicateFrond.cs:12-21: Owner's out-of-combat
            // potion pool, stopping on failed procurement (including Sozu).
            combat.fill_empty_potion_slots_for_relic(owner);
        },
        _ => {},
    },
    ..DEFAULT
};
