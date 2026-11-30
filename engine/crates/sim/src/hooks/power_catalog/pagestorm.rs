use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // Models/Powers/PagestormPower.cs AfterCardDrawn includes extra draws.
    on_card_drawn: Some(|combat, p, owner, k| {
        let amount = combat.pw_amount(p);
        if combat.cards[k as usize].owner == owner && combat.cards[k as usize].is_ethereal() {
            combat.draw_cards(owner, amount, false);
        }
    }),
    ..DEFAULT
};
