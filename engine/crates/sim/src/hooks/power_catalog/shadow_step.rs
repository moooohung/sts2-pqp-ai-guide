use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // powers/remaining_c.py:551-554
    after_side_turn_start: Some(|combat, p, owner, side| {
        let amount = combat.pw_amount(p);
        if side == Side::Player {
            combat.creature_apply_power(owner, PowerId::DoubleDamage, amount, None, None, false, false);
            combat.powers[p as usize].amount = 0;
        }
    }),
    ..DEFAULT
};
