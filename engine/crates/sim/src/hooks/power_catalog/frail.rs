use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    block_multiplicative: Some(|_, _, owner, target, props, _, _| {
        if target == owner && props.is_powered_block() {
            FRAIL_MULTIPLIER
        } else {
            1.0
        }
    }),
    tick_enemy_side: Some(families::vulnerable_tick_enemy_side),
    ..DEFAULT
};
