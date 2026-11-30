use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // powers/remaining_c.py:1662-1671
    damage_multiplicative: Some(|combat, p, owner, dealer, target, props, _, _| {
        let amount = combat.pw_amount(p);
        if props.is_powered_attack()
            && combat.dealt_by_owner_or_pet(owner, dealer)
            && target.is_some_and(|t| combat.has_power(t, PowerId::Weak))
        {
            1.0 + amount as f64 / 100.0
        } else {
            1.0
        }
    }),
    untargeted_mul: Untargeted::Neutral,
    ..DEFAULT
};
