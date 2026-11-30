use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_turn_end: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        if side == combat.cr(owner).side {
            combat.deal_damage(Some(owner), owner, amount, Props::UNPOWERED);
        }
    }),
    ..DEFAULT
};
