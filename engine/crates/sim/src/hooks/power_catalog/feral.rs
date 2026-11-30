use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_modifying_card_play_result: Some(|combat, p, _| combat.powers[p as usize].vars[0] += 1),
    // c2: remaining_a.py FeralPower: a 0-energy Attack returns to the top of the hand
    // until `amount` of them did this turn (vars[0] = zero-cost attacks returned).
    modify_card_play_result: Some(|combat, p, owner, k, energy_value, pile, pos| {
        let card = &combat.cards[k as usize];
        let pw = &combat.powers[p as usize];
        if card.owner == owner && card.card_type == CardType::Attack && energy_value == 0 && !card.cv.is_dupe
            && pw.vars[0] < pw.amount {
            (PileKind::Hand, PilePos::Top)
        } else {
            (pile, pos)
        }
    }),
    ..DEFAULT
};
