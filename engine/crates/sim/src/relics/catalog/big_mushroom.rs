use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // BigMushroom.cs ModifyHandDraw: only Owner's first turn.
    // Frozen r7 relics/shop_event.py:1023 BigMushroom uses round_number
    // == 1 instead, applying the penalty again on round-one extra turns.
    hand_draw: |combat, _, owner, draw, late| if !late && combat.players[owner].turn_number == 1 { (draw - 2).max(0) } else { draw },
    ..DEFAULT
};
