use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_power_amount_changed: Some(|combat, p, owner, target, changed_id, delta, _, _| {
        if target == owner
            && changed_id == PowerId::Ritual
            && delta > 0
            && combat.cr(owner).side == Side::Enemy
            // RitualPower.cs:37: only while the enemy side is acting.
            && combat.side == Side::Enemy
            && combat.powers[p as usize].amount == delta
        {
            combat.powers[p as usize].skip_next_tick = true;
        }
    }),
    after_turn_end: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        if side == combat.cr(owner).side {
            if combat.powers[p as usize].skip_next_tick {
                combat.powers[p as usize].skip_next_tick = false;
            } else {
                combat.creature_apply_power(
                    owner,
                    PowerId::Strength,
                    amount,
                    Some(owner),
                    None,
                    false,
                    false,
                );
            }
        }
    }),
    ..DEFAULT
};
