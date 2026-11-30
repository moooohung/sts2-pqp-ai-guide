use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // powers/turn_effects.py:302-304
    after_player_turn_start: Some(|combat, p, owner, _| {
        if combat.cr(owner).is_player {
            let amount = combat.pw_amount(p);
            combat.request_discard(owner, amount);
        }
    }),
    // powers/turn_effects.py:299-300
    character_modify_hand_draw: Some(|combat, p, draw| Some(draw + combat.pw_amount(p))),
    ..DEFAULT
};
