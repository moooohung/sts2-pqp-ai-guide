use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        Hook::AfterCombatEnd => {
            // ChosenCheese.AfterCombatEnd -> CreatureCmd.GainMaxHp(Owner).
            combat.gain_max_hp_for_relic(owner, 1);
        },
        _ => {},
    },
    ..DEFAULT
};
