use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_turn_end: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        if side == combat.cr(owner).side {
            combat.set_recorded_power_amount(p,combat.powers[p as usize].amount-1);
        }
    }),
    should_flush: Some(|c, owner| c != owner),
    ..DEFAULT
};
