use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // powers/damage_reactions.py ThornsPower: unpowered damage back at the attacker,
    // with the active card source cleared while it resolves.
    before_damage_received: Some(|combat, p, owner, target, dealer, props| {
        if target == owner && let Some(d) = dealer {
            // ThornsPower.cs:15 (0.113.0): powered attacks only.
            if props.is_powered_attack() {
                let amount = combat.powers[p as usize].amount;
                combat.record_public_power(p,"trigger",Some(amount),true,true);
                let prev = combat.active_card.take();
                combat.deal_damage(Some(owner), d, amount, Props::UNPOWERED);
                combat.active_card = prev;
            }
        }
    }),
    ..DEFAULT
};
