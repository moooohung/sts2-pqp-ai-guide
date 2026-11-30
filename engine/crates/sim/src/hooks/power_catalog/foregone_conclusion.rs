use super::*;
use crate::choice::{ChoiceSrc, Resolver};

pub(super) const HOOKS: PowerHooks = PowerHooks {
    before_hand_draw: Some(|c, p, owner, _| {
        let amount = c.powers[p as usize].amount;
        if !c.cr(owner).is_player { return; }
        c.shuffle_if_needed(owner);
        if amount > 0 && !c.players[owner].draw.is_empty() {
            // PowerCmd.Remove awaits the selection: the resolver removes the power once the
            // picks are in hand (gate MP seed 34376246011653 keeps it through the open choice).
            let cards = crate::content::draw_selector_order_pub(c, owner);
            let n = (amount as usize).min(cards.len()) as u16;
            let resolver = Resolver {
                src: ChoiceSrc::Card(CardId::ForegoneConclusion), k: 0, target: Some(owner), step: 1, arg: 0,
            };
            // The power's Owner selects (ForegoneConclusionPower.cs: Owner.Player), not the owner
            // of card slot 0 the card-sourced resolver would name.
            c.request_multi_card_choice_for_player(owner, &cards, PileKind::Draw, resolver, n, Some(n), false);
        } else {
            c.remove_power(owner, p);
        }
    }),
    ..OWNER_HAND_DRAW
};
