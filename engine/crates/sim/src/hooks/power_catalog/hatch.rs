use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_turn_end: Some(|combat, p, _, side| {
        let amount = combat.powers[p as usize].amount;
        if side == Side::Enemy {
            combat.set_recorded_power_amount(p,combat.powers[p as usize].amount-1);
        }
    }),
    ..DEFAULT
};
