use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    damage_multiplicative: Some(|combat, _, owner, dealer, target, props, _, _| {
        if target == Some(owner)
            && props.is_powered_attack()
            && dealer.is_some_and(|d| combat.has_power(d, PowerId::Vulnerable))
        {
            0.5
        } else {
            1.0
        }
    }),
    tick_enemy_side: Some(families::vulnerable_tick_enemy_side),
    untargeted_mul: Untargeted::Neutral,
    ..DEFAULT
};
