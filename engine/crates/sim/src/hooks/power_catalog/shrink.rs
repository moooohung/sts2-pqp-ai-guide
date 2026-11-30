use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // powers/common.py ShrinkPower.after_turn_end
    after_turn_end: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        if amount >= 0 && side == combat.cr(owner).side {
            combat.set_recorded_power_amount(p,combat.powers[p as usize].amount-1);
        }
    }),
    // powers/common.py ShrinkPower.modify_damage_multiplicative
    damage_multiplicative: Some(|_, _, owner, dealer, _, props, _, _| {
        if dealer == Some(owner) && props.is_powered_attack() { 0.7 } else { 1.0 }
    }),
    untargeted_mul: Untargeted::Query,
    ..DEFAULT
};
