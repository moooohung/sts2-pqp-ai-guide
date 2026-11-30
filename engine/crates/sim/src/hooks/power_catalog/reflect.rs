use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // C# ReflectPower.AfterDamageReceived: reflect blocked damage, not HP lost.
    after_damage_received: Some(|combat, _, owner, target, dealer, _, blocked_damage, props| {
        if target == owner && props.is_powered_attack() && let Some(dealer) = dealer {
            if blocked_damage > 0 {
                combat.deal_damage(Some(owner), dealer, blocked_damage, Props::UNPOWERED);
            }
        }
    }),
    // C# ReflectPower.AfterSideTurnStart.
    after_side_turn_start: Some(|combat, p, owner, side| {
        let amount = combat.pw_amount(p);
        let own_side = side == combat.cr(owner).side;
        if own_side {
            combat.set_recorded_power_amount(p,combat.powers[p as usize].amount-1);
            if combat.powers[p as usize].amount <= 0 {
                combat.remove_power(owner, p);
            }
        }
    }),
    ..DEFAULT
};
