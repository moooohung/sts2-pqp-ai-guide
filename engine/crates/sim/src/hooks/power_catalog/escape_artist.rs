use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_turn_end: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        if side == combat.cr(owner).side && amount > 1 {
            combat.set_recorded_power_amount(p,combat.powers[p as usize].amount-1);
        }
    }),
    ..DEFAULT
};
