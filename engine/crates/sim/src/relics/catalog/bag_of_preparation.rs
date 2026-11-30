use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // BagOfPreparation.cs ModifyHandDraw: player == Owner, TurnNumber <= 1.
    hand_draw: |combat, _, owner, draw, late| if !late && combat.players[owner].turn_number <= 1 { draw + 2 } else { draw },
    ..DEFAULT
};
