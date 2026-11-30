use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_turn_end_late: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        if side == combat.cr(owner).side {
            combat.plain_damage(Some(owner), owner, amount, Props::UNPOWERED, None);
        }
    }),
    ..DEFAULT
};
