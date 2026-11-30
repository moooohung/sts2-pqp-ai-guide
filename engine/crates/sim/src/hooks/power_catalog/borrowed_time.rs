use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // Models/Powers/BorrowedTimePower.TryModifyEnergyCostInCombat.
    card_cost: Some(|combat, p, owner, k, cost, late| {
        let card_owner = combat.cards[k as usize].owner;
        let amount = combat.powers[p as usize].amount;
        if !late && card_owner == owner { Some(cost + amount) } else { None }
    }),
    character_after_turn_end: Some(families::sic_em_character_after_turn_end),
    ..DEFAULT
};
