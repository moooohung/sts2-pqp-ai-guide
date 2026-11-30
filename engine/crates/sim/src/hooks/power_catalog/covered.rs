use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // C# OrbitPower / MonologuePower.InstanceType: each application has its own
    // counter and internal data; creature_apply_power uses the instanced metadata.
    // CoveredPower.AfterApplied's localized name has no further combat hook.
    after_power_amount_changed: Some(|_, _, _, _, _, _, _, _| {}),
    character_after_turn_end: Some(families::covered_character_after_turn_end),
    // C# CoveredPower/InterceptPower.ModifyDamageMultiplicative.
    damage_multiplicative: Some(|_, _, owner, _, target, props, _, _| {
        if target == Some(owner) && props.is_powered_attack() { 0.0 } else { 1.0 }
    }),
    // CoveredPower.AfterRemoved: update this applier's Intercept set.
    on_removed: Some(|combat, p, owner| {
        if let Some(a) = combat.powers[p as usize].applier
            && let Some(ip) = combat.find_power(a, PowerId::Intercept)
            && !combat.cr(owner).power_list().into_iter().any(|q| q != p
                && combat.powers[q as usize].id == PowerId::Covered
                && combat.powers[q as usize].applier == Some(a))
        {
            combat.powers[ip as usize].vars[0] &= !(1 << owner);
            if combat.powers[ip as usize].vars[0] == 0 { combat.remove_power(a, ip); }
        }
    }),
    untargeted_mul: Untargeted::Neutral,
    ..DEFAULT
};
