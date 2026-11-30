use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    hp_lost: Some(|combat, p, owner, target, hook, amount, _| {
        if hook == Hook::ModifyHpLostBeforeOstyLate && target == owner && amount != 0 {
            amount.min(combat.powers[p as usize].amount)
        } else {
            amount
        }
    }),
    ..DEFAULT
};
