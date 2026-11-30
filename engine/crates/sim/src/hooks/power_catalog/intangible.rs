use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    damage_cap: Some(|_, _, owner, _, target, _| {
        if target != Some(owner) {
            f64::INFINITY
        } else {
            // IntangiblePower.cs:42 caps damage at 1 BEFORE block.
            // TheBoot.cs:26 raises only final nonzero HP loss later.
            1.0
        }
    }),
    hp_lost: Some(|combat, _, c, target, hook, amount, _| {
        if hook != Hook::ModifyHpLost {
            combat.unported("modify_hp_lost");
            return amount;
        }
        let mut result = amount;
        if target == c && result != 0 {
            // IntangiblePower.cs:19: always one; Boot is
            // a distinct, subsequent AfterOstyLate modifier.
            result = result.min(1);
        }
        result
    }),
    tick_enemy_side: Some(families::vulnerable_tick_enemy_side),
    neutral_untargeted_cap: true,
    ..DEFAULT
};
