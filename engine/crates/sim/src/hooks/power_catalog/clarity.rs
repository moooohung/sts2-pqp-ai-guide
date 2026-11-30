use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_side_turn_start: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        if side == combat.cr(owner).side {
            combat.set_recorded_power_amount(p,combat.powers[p as usize].amount-1);
        }
    }),
    hand_draw: Some(|_, _, draw| (draw + 1, false)),
    ..DEFAULT
};
