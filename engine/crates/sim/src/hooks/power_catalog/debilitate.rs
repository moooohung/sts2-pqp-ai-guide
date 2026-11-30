use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // Models/Powers/DebilitatePower.cs AfterSideTurnEnd.
    character_after_turn_end: Some(|combat, _, owner, side| {
        let own_side = side == combat.cr(owner).side;
        if own_side {
            combat.creature_apply_power(owner, PowerId::Debilitate, -1, None, None, false, false);
        }
    }),
    ..DEFAULT
};
