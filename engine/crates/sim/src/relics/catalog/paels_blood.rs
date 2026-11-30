use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // Models/Relics/PaelsBlood.cs:14: player == Owner (guard above).
    hand_draw: |_, _, _, draw, late| if !late { draw + 1 } else { draw },
    ..DEFAULT
};
