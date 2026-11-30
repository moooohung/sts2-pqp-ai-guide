use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // Preserve the Draw batch across a shuffle selector; there is no callback work afterward.
    hand_emptied: Some(|c, owner| { c.draw_cards_for_branch(owner, 1); }),
    ..DEFAULT
};
