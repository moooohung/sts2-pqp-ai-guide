use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // Frozen r7 powers/monster.py HardenedShellPower.after_damage_received:
    // track actual HP loss, including damage received after its cap modifier ran.
    after_damage_received: Some(|combat, p, owner, target, _, damage, _, _| {
        if target == owner && damage > 0 {
            combat.powers[p as usize].vars[0] += damage;
            if combat.powers[p as usize].vars[0] >= combat.powers[p as usize].amount {
                combat.cr_mut(owner).hp_display_infinite = true;
            }
        }
    }),
    // Frozen r7 powers/monster.py HardenedShellPower.before_side_turn_start:
    // reset the private damage-taken tracker for every side turn.
    before_side_turn_start: Some(|combat, p, owner, _| {
        combat.powers[p as usize].vars[0] = 0;
        combat.cr_mut(owner).hp_display_infinite = false;
    }),
    hp_lost: Some(|combat, p, c, target, hook, amount, _| {
        if hook != Hook::ModifyHpLostBeforeOstyLate {
            combat.unported("modify_hp_lost");
            return amount;
        }
        let mut result = amount;
        if target == c && result != 0 {
            let remaining = (combat.powers[p as usize].amount
                - combat.powers[p as usize].vars[0])
                .max(0);
            result = result.min(remaining);
        }
        result
    }),
    ..DEFAULT
};
