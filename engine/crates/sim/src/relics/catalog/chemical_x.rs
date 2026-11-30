use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // ChemicalX.cs ModifyXValue: only the card Owner, never another seat.
    modify_x: |c, owner, k, value| if c.cards[k as usize].owner == owner { value + 2 } else { value },
    ..DEFAULT
};
