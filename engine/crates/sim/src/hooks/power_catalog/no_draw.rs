use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_turn_end: Some(|combat, p, _, _| {
        let amount = combat.powers[p as usize].amount;
        combat.powers[p as usize].amount = 0;
    }),
    should_draw: Some(|from_hand_draw| from_hand_draw),
    ..DEFAULT
};
