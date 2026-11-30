use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    internal_power: Some(PowerId::Dexterity),
    // powers/turn_effects.py:766-776
    after_power_amount_changed: Some(|combat, p, owner, target, changed_id, delta, applier, source| {
        let id = combat.powers[p as usize].id;
        if owner == target && changed_id == id && delta != 0 && !combat.consume_ignore_next_instance(p) {
            combat.creature_apply_power(owner, PowerId::Dexterity, delta, applier, source, false, false);
        }
    }),
    character_after_turn_end: Some(families::anticipate_character_after_turn_end),
    ..DEFAULT
};
