use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // powers/remaining_b.py:1170-1179
    before_hand_draw: Some(|combat, p, owner, turn_owner| {
        if owner == turn_owner && combat.cr(owner).is_player
            && let Some(index) = combat.nightmare_cards.iter().position(|e| e.0 == p)
        {
            let (_, k) = combat.nightmare_cards.remove(index);
            for _ in 0..combat.pw_amount(p) {
                combat.clone_card_to_hand(k);
            }
            combat.remove_power(owner, p);
        }
    }),
    ..DEFAULT
};
