use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // C# TankPower.AfterApplied is handled only on fresh application in Combat.
    // GuardedPower.AfterApplied only sets the localized applier name.
    after_power_amount_changed: Some(|_, _, _, _, _, _, _, _| {}),
    damage_multiplicative: Some(|_, _, owner, _, target, props, _, _| {
        if target == Some(owner) && props.is_powered_attack() { 1.5 } else { 1.0 }
    }),
    on_removed: Some(families::intercept_on_removed),
    untargeted_mul: Untargeted::Neutral,
    ..DEFAULT
};
