//! Shared card creation, cloning and discard commands used by character powers.

use crate::card::{CId, KRef};
use crate::choice::{ChoiceSrc, Resolver};
use crate::combat::{Combat, PileKind, PilePos};
use crate::tables::*;

impl Combat {
    /// `add_generated_card_to_creature_hand(owner, make_shiv(upgraded))` (cards/status.py:1206).
    pub(crate) fn add_shiv_to_hand(&mut self, owner: CId, upgraded: bool) {
        if let Some(k) = self.new_card(owner, CardId::Shiv, upgraded) {
            self.add_generated_card(k, PileKind::Hand, PilePos::Bottom, true);
        }
    }

    /// CardModel.CreateClone (0.113.0, CardModel.cs:2378-2394): a dupe clones the card
    /// it duplicates, not itself. Draws a fresh instance id.
    pub(crate) fn create_clone(&mut self, k: KRef) -> crate::card::Card {
        let card = &self.cards[k as usize];
        let source = if card.cv.is_dupe { card.cv.dupe_of.unwrap_or(k) } else { k };
        let iid = self.run.new_card_id();
        let mut clone = self.cards[source as usize].clone_with_id(iid);
        // CardModel.AfterCloned: DeckVersion = null, so Swipe and deck-bound effects skip it.
        clone.deck_version = None;
        clone
    }

    /// `clone_card_to_hand(owner, card)` (core/combat.py:3068-3072).
    pub(crate) fn clone_card_to_hand(&mut self, k: KRef) {
        let clone = self.create_clone(k);
        let g = self.cards.len() as KRef;
        self.card_hook_mask |= CARD_HOOKS[clone.id.index()];
        self.cards.push(clone);
        self.add_generated_card(g, PileKind::Hand, PilePos::Bottom, true);
    }

    /// `request_discard(owner, count)` (core/combat.py:2479-2504): a plain hand -> discard
    /// move with the discard hook, no Sly auto-play.
    pub(crate) fn request_discard(&mut self, owner: CId, count: i32) {
        if count <= 0 {
            return;
        }
        let n = if self.collect_setup_choices { count as u16 }
            else { (count as usize).min(self.players[owner].hand.len()) as u16 };
        if n == 0 && !self.collect_setup_choices {
            return;
        }
        let hand: Vec<KRef> = self.players[owner].hand.to_vec();
        let r = Resolver { src: ChoiceSrc::Card(CardId::ToolsOfTheTrade), k: 0, target: None, step: 1, arg: 0 };
        self.request_multi_card_choice_for_player(owner, &hand, PileKind::Hand, r, n, Some(n), false);
    }

    /// The `request_discard` resolver.
    pub(crate) fn resolve_request_discard(&mut self, selected: &[KRef]) {
        for &k in selected {
            let p = &mut self.players[self.cards[k as usize].owner];
            if let Some(pos) = p.hand.iter().position(|&x| x == k) {
                p.hand.remove(pos);
                p.discard.push(k);
                self.fire_after_card_changed_piles(k, PileKind::Hand, None);
                self.fire_after_card_discarded(k);
                // Commands/CardCmd.cs:153-154, including ToolsOfTheTrade discards.
                self.fire_relic_after_card_discarded(k);
            }
        }
    }

}
