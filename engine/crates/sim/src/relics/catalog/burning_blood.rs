use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        Hook::AfterCombatVictory => {
            // BurningBlood.AfterCombatVictory heals Owner.Creature, never
            // LocalContext's player; CreatureCmd.Heal applies the HP cap.
            if combat.cr(owner).is_alive() {
                combat.heal(owner, 6);
            }
        },
        _ => {},
    },
    ..DEFAULT
};
