use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_turn_end: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        // powers/remaining_a.py:278-288.
        if side == combat.cr(owner).side {
            if amount > 1 {
                combat.set_recorded_power_amount(p,combat.powers[p as usize].amount-1);
            } else {
                combat.escape_monster(owner);
                combat.powers[p as usize].amount = 0;
            }
        }
    }),
    ..DEFAULT
};
