use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_side_turn_start: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        if side == combat.cr(owner).side {
            combat.creature_apply_power(
                owner,
                PowerId::Strength,
                amount,
                None,
                None,
                false,
                false,
            );
        }
    }),
    ..DEFAULT
};
