use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // Models/Powers/ShroudPower.AfterPowerAmountChanged has no delta/sign
    // or target restriction: every Doom change attributed to this owner.
    after_power_amount_changed: Some(|combat, p, owner, _, changed_id, _, applier, _| {
        if applier == Some(owner) && changed_id == PowerId::Doom {
            let gained = combat.power_gain_unpowered_block(owner, combat.pw_amount(p));
            if gained > 0 {
                combat.record_block_gained_event(owner, Props::UNPOWERED, None);
            }
        }
    }),
    ..DEFAULT
};
