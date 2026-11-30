use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    internal_power: Some(PowerId::Strength),
    after_power_amount_changed: Some(|combat, p, owner, target, changed_id, delta, applier, source| {
        if target == owner
            && changed_id == PowerId::FlexPotion
            && delta != 0
            // TemporaryStrengthPower.BeforeApplied already applied the
            // first stack's Strength before this power was attached.
            && delta != combat.powers[p as usize].amount
            && !combat.consume_ignore_next_instance(p)
        {
            combat.creature_apply_power(
                owner, PowerId::Strength, delta, applier, source, false, false,
            );
        }
    }),
    after_turn_end: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        if side == combat.cr(owner).side {
            combat.creature_apply_power(
                owner, PowerId::Strength, -amount, Some(owner), None, false, false,
            );
            combat.powers[p as usize].amount = 0;
        }
    }),
    ..DEFAULT
};
