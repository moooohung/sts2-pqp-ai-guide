use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, _, hook, _| match hook {
        Hook::BeforeHandDraw => {
            combat.run.relics[r].counter = (combat.run.relics[r].counter + 1) % 3;
        },
        _ => {},
    },
    hand_draw: |combat, r, _, draw, late| if !late && combat.run.relics[r].counter == 0 { draw + 1 } else { draw },
    ..DEFAULT
};
