use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // C# TheGambitPower.AfterDamageReceived: remove before normal (preventable) Kill.
    after_damage_received: Some(|combat, p, owner, target, _, damage, _, props| {
        if target == owner && damage > 0 && props.is_powered_attack() {
            combat.remove_power(owner, p);
            combat.kill_creature(owner);
        }
    }),
    ..DEFAULT
};
