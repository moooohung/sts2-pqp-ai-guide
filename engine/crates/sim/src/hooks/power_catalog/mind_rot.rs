use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    hand_draw: Some(|combat, p, draw| ((draw - combat.powers[p as usize].amount).max(0), false)),
    ..DEFAULT
};
