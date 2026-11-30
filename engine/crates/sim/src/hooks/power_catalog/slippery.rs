use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // SlipperyPower.AfterDamageReceived: only hp actually lost (`UnblockedDamage >= 1`).
    after_damage_received: Some(|combat, p, owner, target, _, damage, _, _| {
        if target == owner && damage >= 1 {
            combat.powers[p as usize].amount -= 1;
            if combat.powers[p as usize].amount <= 0 {
                combat.remove_power(owner, p);
            }
        }
    }),
    // SlipperyPower.ModifyHpLostAfterOsty: hp loss of 1 or more becomes 1,
    // after block and for every damage source (orbs included).
    hp_lost: Some(|combat, _, c, target, hook, amount, _| {
        if hook != Hook::ModifyHpLost {
            combat.unported("modify_hp_lost");
            return amount;
        }
        let mut result = amount;
        if target == c && result >= 1 {
            result = 1;
        }
        result
    }),
    ..DEFAULT
};
