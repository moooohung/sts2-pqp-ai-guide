use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // powers/block_modifiers.py:55-58
    after_side_turn_start: Some(|combat, p, _, side| {
        let amount = combat.pw_amount(p);
        if side == Side::Player {
            combat.set_recorded_power_amount(p,combat.powers[p as usize].amount-1);
        }
    }),
    // powers/block_modifiers.py:50-53
    character_should_clear_block: Some(|_, _, owner, c| Some(owner != c)),
    ..DEFAULT
};
