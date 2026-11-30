//! Owner-indexed relic plumbing. Admission is deliberately opt-in per audited relic.
use crate::{card::{Card, CId}, combat::{Combat, PLAYER}, tables::*};

impl Combat {
    pub(crate) fn owned_relic_damage_points(&self, owner: CId, id: RelicId, fault: &mut Option<&'static str>) -> f64 {
        if self.query_relic_owner_has_enabled(owner, id, fault) { super::catalog::get(id).damage_percentage_points } else { 0.0 }
    }

    /// Inline power/relic interactions must use the same admission gate as hooks.
    pub(crate) fn relic_owner_has_enabled(&mut self, owner: CId, id: RelicId) -> bool {
        let mut fault = None;
        let enabled = self.query_relic_owner_has_enabled(owner, id, &mut fault);
        self.apply_query_fault(fault);
        enabled
    }

    pub(crate) fn query_relic_owner_has_enabled(&self, owner: CId, id: RelicId,
        fault: &mut Option<&'static str>) -> bool {
        for r in 0..self.run.relics.len() {
            if self.run.relics[r].owner == owner && self.run.relics[r].id == id
                && self.query_relic_enabled(r, fault) {
                return true;
            }
        }
        false
    }

    pub(crate) fn relic_owner_deck(&self, owner: CId) -> &[Card] {
        if owner == PLAYER { &self.run.deck } else { &self.players[owner].persistent_deck }
    }

    pub(crate) fn relic_owner_deck_mut(&mut self, owner: CId) -> &mut Vec<Card> {
        if owner == PLAYER { &mut self.run.deck } else { &mut self.players[owner].persistent_deck }
    }

    pub(crate) fn with_relic_owner_deck<T>(&mut self, owner: CId, f: impl FnOnce(&mut crate::combat::RunCtx) -> T) -> T {
        // Reuse the existing upgrade/identity bookkeeping, without copying it or
        // changing the shared instance-id/cache/RNG sequence. Restore both decks.
        if owner != PLAYER {
            std::mem::swap(&mut self.run.deck, &mut self.players[owner].persistent_deck);
        }
        let result = f(&mut self.run);
        if owner != PLAYER {
            std::mem::swap(&mut self.run.deck, &mut self.players[owner].persistent_deck);
        }
        result
    }

    pub(crate) fn relic_owner_deck_card_upgradable(&mut self, owner: CId, i: usize) -> bool {
        self.with_relic_owner_deck(owner, |run| run.is_deck_card_upgradable(i))
    }

    pub(crate) fn relic_owner_upgrade_deck_card(&mut self, owner: CId, i: usize) {
        self.with_relic_owner_deck(owner, |run| run.upgrade_deck_card(i));
    }

    pub(crate) fn relic_owner_gold(&mut self, owner: CId) -> Option<i32> {
        if owner == PLAYER { Some(self.run.gold) }
        else if let Some(gold) = self.players[owner].gold { Some(gold) }
        else { self.unported("relic owner initial gold not supplied"); None }
    }

    pub(crate) fn relic_owner_potions(&mut self, owner: CId) -> Option<&mut Vec<Option<PotionId>>> {
        if owner == PLAYER { Some(&mut self.run.potions) }
        else if self.players[owner].potions.is_some() { self.players[owner].potions.as_mut() }
        else { self.unported("relic owner potion inventory not supplied"); None }
    }
}
