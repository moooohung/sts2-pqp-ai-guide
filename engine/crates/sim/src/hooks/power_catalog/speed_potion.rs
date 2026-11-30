use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    internal_power: Some(PowerId::Dexterity),
    after_power_amount_changed: Some(|combat, p, owner, target, changed_id, delta, applier, source| {
        if target == owner
            && changed_id == PowerId::SpeedPotion
            && delta != 0
            // TemporaryDexterityPower.BeforeApplied handled the first stack.
            && delta != combat.powers[p as usize].amount
            && !combat.consume_ignore_next_instance(p)
        {
            combat.creature_apply_power(
                owner, PowerId::Dexterity, delta, applier, source, false, false,
            );
        }
    }),
    after_turn_end: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        if side == combat.cr(owner).side {
            combat.creature_apply_power(
                owner, PowerId::Dexterity, -amount, Some(owner), None, false, false,
            );
            combat.powers[p as usize].amount = 0;
        }
    }),
    ..DEFAULT
};
