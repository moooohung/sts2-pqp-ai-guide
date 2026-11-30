use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // DrawCardsNextTurnPower.AfterModifyingHandDraw removes the modifier.
    hand_draw: Some(|combat, p, draw| {
        let next = draw + combat.powers[p as usize].amount;
        (next, next != draw)
    }),
    ..DEFAULT
};
