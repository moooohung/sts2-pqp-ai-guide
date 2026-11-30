use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    damage_multiplicative: Some(|_, _, owner, _, target, props, _, _| {
        if target == Some(owner) && props.is_powered_attack() {
            0.5
        } else {
            1.0
        }
    }),
    untargeted_mul: Untargeted::Neutral,
    ..DEFAULT
};
