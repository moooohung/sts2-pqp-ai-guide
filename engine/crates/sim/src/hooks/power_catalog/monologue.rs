use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // C# OrbitPower / MonologuePower.InstanceType: each application has its own
    // counter and internal data; creature_apply_power uses the instanced metadata.
    // CoveredPower.AfterApplied's localized name has no further combat hook.
    after_power_amount_changed: Some(|_, _, _, _, _, _, _, _| {}),
    ..DEFAULT
};
