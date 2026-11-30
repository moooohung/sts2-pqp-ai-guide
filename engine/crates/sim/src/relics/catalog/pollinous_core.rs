use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // Models/Relics/PollinousCore.cs:88 increments for the owner's hand draw,
    // not BeforeSideTurnStart as in r7.
    mask: Mask::replace(&[Hook::BeforeSideTurnStart], &[Hook::BeforeHandDraw]),
    event: |combat, r, _, hook, _| match hook {
        Hook::BeforeHandDraw => {
            // Models/Relics/PollinousCore.cs:88: player == Owner (dispatch guard).
            combat.run.relics[r].counter += 1;
        },
        _ => {},
    },
    // Models/Relics/PollinousCore.cs:104: activates at >= Turns.
    hand_draw: |combat, r, _, draw, late| if !late && combat.run.relics[r].counter >= 4 { draw + 2 } else { draw },
    after_hand_draw: |c, r| c.run.relics[r].counter = 0,
    ..DEFAULT
};
