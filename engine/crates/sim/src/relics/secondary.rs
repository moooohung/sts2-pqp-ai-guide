//! Combat entry points without an ordinary `Hook`/`Ev` pair. Keep each entry point's
//! admission checks in their original position: checking an unaudited owner can set a fault.
use super::*;

impl Combat {
    fn visit_registered<F>(&mut self, field: impl Fn(&catalog::RelicHooks) -> Option<F>,
        mut visit: impl FnMut(&mut Self, usize, F)) {
        // Capture the inventory length, but read the slot and its state only when reached.
        for r in 0..self.run.relics.len() {
            if let Some(run) = field(catalog::get(self.run.relics[r].id)) { visit(self, r, run); }
        }
    }

    /// Pre-room recorder snapshots only. RunManager has already paid out normal room entry.
    pub fn relic_base_room_entered(&mut self) {
        self.visit_registered(|h| h.base_room, |c, r, run| run(c, r));
    }

    pub(crate) fn relic_initial_enemy_room_entered(&mut self, enemy: CId) {
        self.visit_registered(|h| h.initial_enemy, |c, r, run| {
            if c.relic_enabled(r) { run(c, r, enemy); }
        });
    }

    pub(crate) fn relics_after_died_to_doom(&mut self, doomed: &[CId]) {
        self.visit_registered(|h| h.after_doom, |c, r, run| {
            if c.relic_enabled(r) { run(c, c.run.relics[r].owner, doomed); }
        });
    }

    pub(crate) fn relic_after_flush(&mut self, owner: CId, retained: &[KRef]) {
        self.visit_registered(|h| h.after_flush, |c, r, run| {
            if c.run.relics[r].owner == owner && c.relic_enabled(r) { run(c, retained); }
        });
    }

    pub(crate) fn relic_after_gold_gained(&mut self, owner: CId) {
        self.visit_registered(|h| h.after_gold, |c, r, run| {
            if c.run.relics[r].owner == owner && c.relic_enabled(r) { run(c, owner); }
        });
    }

    pub(crate) fn fire_relic_after_hand_emptied_for_player(&mut self, owner: CId) {
        self.visit_registered(|h| h.hand_emptied, |c, r, run| {
            let relic = &c.run.relics[r];
            if relic.enabled && relic.owner == owner && c.players[owner].hooks_active { run(c, owner); }
        });
    }

    pub(crate) fn relics_after_orb_channeled(&mut self, owner: CId) {
        self.visit_registered(|h| h.orb_channeled, |c, r, run| {
            if c.run.relics[r].owner == owner && c.relic_enabled(r) { run(c, r, owner); }
        });
    }

    pub(crate) fn fire_relic_after_potion_procured(&mut self, _owner: CId) { self.potion_inventory_changed(true); }
    pub(crate) fn fire_relic_after_potion_discarded(&mut self, _owner: CId) { self.potion_inventory_changed(false); }

    fn potion_inventory_changed(&mut self, procured: bool) {
        if self.is_over { return; }
        self.visit_registered(|h| h.potion_inventory, |c, r, run| {
            if c.relic_enabled(r) { run(c, r, procured); }
        });
    }

    pub(crate) fn relic_modify_x_value(&mut self, r: usize, owner: CId, k: KRef, value: i32) -> i32 {
        if !self.relic_enabled(r) { return value; }
        (catalog::get(self.run.relics[r].id).modify_x)(self, owner, k, value)
    }

    pub(crate) fn relic_should_prevent_player_death(&mut self, r: usize, owner: CId) -> bool {
        if self.run.relics[r].owner != owner || !self.relic_enabled(r) { return false; }
        (catalog::get(self.run.relics[r].id).prevent_death)(self, r, owner)
    }

    pub(crate) fn relic_should_take_extra_turn(&mut self, r: usize, owner: CId) -> Option<bool> {
        if self.run.relics[r].owner != owner || !self.players[owner].hooks_active || !self.relic_enabled(r) {
            return None;
        }
        (catalog::get(self.run.relics[r].id).extra_turn)(self, r)
    }

    pub(crate) fn relic_after_taking_extra_turn(&mut self, r: usize, owner: CId) {
        if self.run.relics[r].owner == owner && self.relic_enabled(r) {
            (catalog::get(self.run.relics[r].id).after_extra_turn)(self, r);
        }
    }

    pub(crate) fn relic_after_modifying_hand_draw(&mut self, r: usize, owner: CId) {
        if self.run.relics[r].owner == owner && self.relic_enabled(r) {
            (catalog::get(self.run.relics[r].id).after_hand_draw)(self, r);
        }
    }

    pub(crate) fn relic_modify_power_amount_received(&mut self, r: usize, owner: CId, id: PowerId, amount: i32, target: CId) -> i32 {
        if !self.relic_enabled(r) { return amount; }
        (catalog::get(self.run.relics[r].id).power_received)(self, r, owner, id, amount, target)
    }

    pub(crate) fn query_relic_modify_power_amount_given(&self, r: usize, owner: CId, id: PowerId,
        amount: i32, source: Option<KRef>, fault: &mut Option<&'static str>) -> i32 {
        if !self.query_relic_enabled(r, fault) { return amount; }
        (catalog::get(self.run.relics[r].id).power_given)(self, r, owner, id, amount, source)
    }

    pub(crate) fn query_relic_power_given_additive(&self, r: usize, giver: Option<CId>, id: PowerId,
        fault: &mut Option<&'static str>) -> i32 {
        catalog::get(self.run.relics[r].id).power_given_add.map_or(0, |run| run(self, r, giver, id, fault))
    }

    pub(crate) fn relic_modify_hp_lost_after_osty_late(&mut self, r: usize, amount: i32,
        target: CId, dealer: Option<CId>, props: Props) -> i32 {
        match catalog::get(self.run.relics[r].id).late_osty_hp_lost {
            Some(run) if self.relic_enabled(r) => run(self, r, amount, target, dealer, props),
            _ => amount,
        }
    }

    pub(crate) fn relic_modify_card_play_count(&mut self, r: usize, owner: CId, k: KRef, count: i32) -> i32 {
        if !self.relic_enabled(r) { return count; }
        (catalog::get(self.run.relics[r].id).play_count)(self, r, owner, k, count)
    }

    pub(crate) fn relic_after_modifying_card_play_count(&mut self, r: usize, owner: CId, k: KRef) {
        if self.relic_enabled(r) { (catalog::get(self.run.relics[r].id).after_play_count)(self, r, owner, k); }
    }

    pub(crate) fn relic_after_preventing_block_clear(&mut self, r: usize, owner: CId, creature: CId) {
        if self.relic_enabled(r) { (catalog::get(self.run.relics[r].id).after_preventing_clear)(self, owner, creature); }
    }
}
