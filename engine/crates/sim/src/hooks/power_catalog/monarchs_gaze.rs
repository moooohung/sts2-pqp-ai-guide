use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // C# MonarchsGazePower.AfterDamageGiven: every powered attack hit (no damage check).
    after_damage_given: Some(|combat, p, owner, target, dealer, _, _, props| {
        if dealer == Some(owner) && props.is_powered_attack() {
            let amount = combat.pw_amount(p);
            combat.apply_power_from(target, PowerId::MonarchsGazeStrengthDown, amount, Some(owner), None);
        }
    }),
    ..DEFAULT
};
