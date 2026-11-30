use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    internal_power: Some(PowerId::Dexterity),
    // powers/remaining_a.py:146-158
    after_power_amount_changed: Some(|combat, p, owner, target, changed_id, delta, applier, source| {
        if owner == target
            && changed_id == PowerId::Anticipate
            && combat.find_power(owner, PowerId::Anticipate) == Some(p)
            // TemporaryDexterityPower.BeforeApplied handled the fresh
            // application before attachment; only later stacks reach here.
            && delta != combat.pw_amount(p)
            && !combat.consume_ignore_next_instance(p)
        {
            combat.creature_apply_power(owner, PowerId::Dexterity, delta, applier, source, false, false);
        }
    }),
    character_after_turn_end: Some(families::anticipate_character_after_turn_end),
    ..DEFAULT
};
