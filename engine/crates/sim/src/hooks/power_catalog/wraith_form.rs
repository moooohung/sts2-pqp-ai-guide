use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // powers/turn_effects.py:908-910
    after_side_turn_start: Some(|combat, p, owner, side| {
        let amount = combat.pw_amount(p);
        let own_side = side == combat.cr(owner).side;
        if own_side {
            combat.apply_power_from(owner, PowerId::Dexterity, -amount, Some(owner), None);
        }
    }),
    ..DEFAULT
};
