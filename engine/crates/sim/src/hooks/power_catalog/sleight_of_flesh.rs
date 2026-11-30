use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // SleightOfFleshPower.AfterPowerAmountChanged uses the type of this
    // OFFSET, not the resulting power amount; ITemporaryPower is excluded.
    after_power_amount_changed: Some(|combat, p, owner, target, changed_id, delta, applier, _| {
        if delta != 0 && applier == Some(owner) && combat.cr(target).side == Side::Enemy
            && Combat::power_type_for_amount(changed_id, delta) == PowerType::Debuff
            && !power_meta(changed_id).temporary
        {
            let damage = combat.modify_damage(combat.pw_amount(p), Some(owner), target, Props::UNPOWERED, None);
            combat.apply_damage(target, damage, Props::UNPOWERED, Some(owner));
        }
    }),
    ..DEFAULT
};
