use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // powers/damage_modifiers.py:117-120
    character_after_turn_end: Some(|combat, p, _, side| {
        let amount = combat.pw_amount(p);
        if side == Side::Player {
            combat.set_recorded_power_amount(p,combat.powers[p as usize].amount-1);
        }
    }),
    // powers/damage_modifiers.py:105-114
    damage_multiplicative: Some(|combat, _, owner, dealer, _, props, source_card, _| {
        if combat.dealt_by_owner_or_pet(owner, dealer) && props.is_powered_attack() && source_card.is_some() {
            2.0
        } else {
            1.0
        }
    }),
    untargeted_mul: Untargeted::Query,
    ..DEFAULT
};
