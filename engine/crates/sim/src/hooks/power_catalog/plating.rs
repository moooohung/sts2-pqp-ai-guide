use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_side_turn_start: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        if side == combat.cr(owner).side && combat.round != 1 {
            combat.set_recorded_power_amount(p,combat.powers[p as usize].amount-combat.plating_decrement(owner));
        }
    }),
    before_side_turn_start: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        if side == Side::Player && combat.cr(owner).side == Side::Enemy && combat.round == 1 {
            combat.power_gain_unpowered_block(owner, amount);
        }
    }),
    before_turn_end_early: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        if side == combat.cr(owner).side {
            combat.power_gain_unpowered_block(owner, amount);
        }
    }),
    ..DEFAULT
};
