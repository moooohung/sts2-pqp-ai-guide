use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // powers/damage_modifiers.py:285-298
    // Models/Powers/CalcifyPower.ModifyDamageAdditive: Osty only, owned by this player.
    damage_additive: Some(|combat, p, owner, dealer, _, props, _, _, _| {
        let amount = combat.pw_amount(p);
        if props.is_powered_attack() && dealer.is_some_and(|d|
            combat.cr(d).monster_id == "OSTY" && combat.cr(d).pet_owner == Some(owner))
        { amount } else { 0 }
    }),
    untargeted_add: Some(query_untargeted_add),
    ..DEFAULT
};
