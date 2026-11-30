use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // powers/turn_effects.py:138-142
    after_side_turn_start: Some(|combat, p, owner, side| {
        let amount = combat.pw_amount(p);
        let own_side = side == combat.cr(owner).side;
        if own_side {
            for e in combat.hittable_enemies() {
                combat.apply_power_from(e, PowerId::Poison, amount, Some(owner), None);
            }
        }
    }),
    ..DEFAULT
};
