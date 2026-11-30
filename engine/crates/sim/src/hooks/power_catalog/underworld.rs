use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // UnderworldPower.AfterDamageGiven excludes the owner AND its pets,
    // but includes other same-side creatures; blocked damage counts.
    after_damage_given: Some(|combat, p, owner, target, dealer, _, total_damage, props| {
        if let Some(d) = dealer
            && combat.cr(d).side == combat.cr(owner).side && d != owner
            && combat.cr(d).pet_owner != Some(owner)
            && props.is_powered_attack() && total_damage > 0 && combat.can_receive_power(target)
        {
            combat.creature_apply_power(target, PowerId::Doom, total_damage * combat.pw_amount(p),
                Some(owner), None, false, false);
        }
    }),
    // UnderworldPower.AfterSideTurnEnd removes on ENEMY side, irrespective
    // of which player applied the power.
    character_after_turn_end: Some(|combat, p, owner, side| {
        if side == Side::Enemy { combat.remove_power(owner, p); }
    }),
    ..DEFAULT
};
