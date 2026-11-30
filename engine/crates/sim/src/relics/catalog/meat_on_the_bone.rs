use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        Hook::AfterCombatVictoryEarly => {
            // MeatOnTheBone.cs AfterCombatVictoryEarly/WillHealOnCombatFinished:
            // living Owner at <= floor(MaxHp * .5), capped Heal(12).
            if combat.cr(owner).is_alive() && combat.cr(owner).hp <= combat.cr(owner).max_hp / 2 {
                combat.heal(owner, 12);
            }
        },
        _ => {},
    },
    ..DEFAULT
};
