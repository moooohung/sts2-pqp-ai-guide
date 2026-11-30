use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_power_amount_changed: Some(|combat, p, owner, target, changed_id, delta, applier, _| {
        if applier == Some(owner)
            && changed_id == PowerId::Dexterity
            && delta < 0
            && combat.cr(target).is_player
        {
            combat.record_stolen_power(p, target, -delta);
        }
    }),
    ..DEFAULT
};
