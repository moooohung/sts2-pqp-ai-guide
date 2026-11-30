use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // C# PrepTimePower.AfterSideTurnStart.
    after_side_turn_start: Some(|combat, p, owner, side| {
        let amount = combat.pw_amount(p);
        let own_side = side == combat.cr(owner).side;
        if own_side {
            combat.apply_power_from(owner, PowerId::Vigor, amount, Some(owner), None);
        }
    }),
    ..DEFAULT
};
