use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // Fiddle.cs ModifyHandDraw: two extra cards for Owner.
    hand_draw: |_, _, _, draw, late| if late { draw + 2 } else { draw },
    // Fiddle.cs ShouldDraw permits hand draws and enemy-side draws.
    should_draw: |combat, from_hand_draw| if !from_hand_draw && combat.side == Side::Player { Some(false) } else { None },
    ..DEFAULT
};
