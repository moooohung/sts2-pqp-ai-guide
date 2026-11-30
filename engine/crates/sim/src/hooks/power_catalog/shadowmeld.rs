use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // powers/remaining_c.py:576-583
    block_multiplicative: Some(|combat, p, owner, target, _, _, _| {
        if target == owner { 2f64.powi(combat.pw_amount(p)) } else { 1.0 }
    }),
    character_after_turn_end: Some(families::corrosive_wave_character_after_turn_end),
    ..DEFAULT
};
