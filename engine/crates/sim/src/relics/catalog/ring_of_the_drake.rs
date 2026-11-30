use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // Models/Relics/RingOfTheDrake.cs:20: Owner.TurnNumber, not round.
    // Frozen r7 relics/starter.py:75 checks round_number <= 3; extra
    // turns consume the C# owner counter even within the same round.
    hand_draw: |combat, _, owner, draw, late| if !late && combat.players[owner].turn_number <= 3 { draw + 2 } else { draw },
    ..DEFAULT
};
