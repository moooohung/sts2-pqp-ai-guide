use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // Models/Relics/RingOfTheSnake.cs:14: Owner's first hand draw.
    hand_draw: |combat, _, owner, draw, late| if !late && combat.players[owner].turn_number <= 1 { draw + 2 } else { draw },
    ..DEFAULT
};
