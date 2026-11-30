use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // powers/turn_effects.py:537-539 -> core/combat.py:4286-4292
    before_hand_draw: Some(|combat, p, owner, turn_owner| {
        if owner == turn_owner && combat.cr(owner).is_player {
            for _ in 0..combat.pw_amount(p).max(0) {
                combat.add_shiv_to_hand(owner, false);
            }
        }
    }),
    ..DEFAULT
};
