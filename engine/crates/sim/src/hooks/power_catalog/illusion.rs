use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_power_amount_changed: Some(|combat, p, owner, target, changed_id, _, applier, source| {
        // powers/monster.py:657-670 IllusionPower.after_power_amount_changed.
        if target == owner
            && changed_id == PowerId::Illusion
            && combat.powers[p as usize].amount > 0
            && !combat.has_power(owner, PowerId::Minion)
        {
            combat.creature_apply_power(
                owner, PowerId::Minion, 1, applier, source, false, false,
            );
        }
    }),
    ..DEFAULT
};
