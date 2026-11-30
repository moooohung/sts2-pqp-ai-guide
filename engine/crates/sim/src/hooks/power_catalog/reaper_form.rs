use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // ReaperFormPower.AfterDamageGiven: owner's or pet's powered damage, including
    // block, but excluding overkill (Entities/Creatures/DamageResult.TotalDamage).
    after_damage_given: Some(|combat, p, owner, target, dealer, _, total_damage, props| {
        if props.is_powered_attack() && total_damage > 0
            && combat.dealt_by_owner_or_pet(owner, dealer)
            && combat.can_receive_power(target)
        {
            combat.creature_apply_power(target, PowerId::Doom, total_damage * combat.pw_amount(p),
                Some(owner), None, false, false);
        }
    }),
    ..DEFAULT
};
