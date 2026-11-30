use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_turn_end: Some(|combat, p, _, side| {
        let amount = combat.powers[p as usize].amount;
        // powers/block_modifiers.py:71-89.
        if side == Side::Enemy {
            combat.set_recorded_power_amount(p,combat.powers[p as usize].amount-1);
        }
    }),
    block_multiplicative: Some(|_, _, owner, target, props, card, _| {
        if target == owner && props.is_powered_block() && card.is_some() {
            0.0
        } else {
            1.0
        }
    }),
    ..DEFAULT
};
