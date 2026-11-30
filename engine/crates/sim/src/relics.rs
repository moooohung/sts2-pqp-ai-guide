//! r7 combat relic bodies. Per-relic mutable state stays in `Relic`.
use crate::tables::PowerId;
use crate::character::Character;

use arrayvec::ArrayVec;
use smallvec::SmallVec;

use crate::card::{Card, CId, KRef};
use crate::choice::{ChoiceSrc, Resolver};
use crate::combat::{Combat, PileKind, PilePos, Props, MAX_HAND_SIZE, PLAYER};
use crate::creature::Side;
use crate::hooks::Ev;
use crate::tables::*;
mod owner;
pub(crate) mod event_0113;
pub(crate) mod fool_0113;
mod catalog;
mod secondary;
pub use catalog::OWNER_AWARE_RELICS;
pub(crate) use catalog::relic_hook_mask;

impl Combat {

    // PowerCmd.Apply in Models/Relics passes null cardSource, independently of
    // the active play stack (Shuriken.AfterCardPlayed is one example).
    fn apply_relic_power(&mut self, target: CId, id: PowerId, amount: i32, applier: Option<CId>) -> Option<crate::creature::PRef> {
        self.apply_power_from(target, id, amount, applier, None)
    }
    #[inline]
    fn relic_enabled(&mut self, r: usize) -> bool {
        if !self.players[self.run.relics[r].owner].hooks_active { return false; }
        if self.run.relics[r].owner != PLAYER && !catalog::owner_aware(self.run.relics[r].id) {
            if self.fault.is_none() { self.fault_relic = Some(self.run.relics[r].id); }
            self.unported("relic owner hooks not ported");
            return false;
        }
        self.run.relics[r].enabled
    }

    pub(crate) fn apply_query_fault(&mut self, fault: Option<&'static str>) {
        if let Some(reason) = fault {
            if self.fault.is_none() && reason == "relic owner hooks not ported" {
                self.fault_relic = self.run.relics.iter().find(|relic| {
                    self.players[relic.owner].hooks_active && relic.owner != PLAYER
                        && !catalog::owner_aware(relic.id)
                }).map(|relic| relic.id);
            }
            self.unported(reason);
        }
    }

    pub(crate) fn query_relic_enabled(&self, r: usize, fault: &mut Option<&'static str>) -> bool {
        // CombatState.IsModelValidForHooks: modifiers/lifecycle entry points
        // obey Owner.IsActiveForHooks just like normal fire_relics dispatch.
        if !self.players[self.run.relics[r].owner].hooks_active { return false; }
        if self.run.relics[r].owner != PLAYER && !catalog::owner_aware(self.run.relics[r].id) {
            fault.get_or_insert("relic owner hooks not ported");
            return false;
        }
        self.run.relics[r].enabled
    }

    fn relic_gain_energy_for_owner(&mut self, owner: CId, amount: i32) {
        // combat.gain_energy: refused once the combat is over OR ending (r7 core/combat.py).
        if amount > 0 && self.cr(owner).is_alive() && !self.is_over_or_ending() {
            self.players[owner].energy+= amount;
        }
    }

    fn relic_gain_block_for_owner(&mut self, owner: CId, amount: i32) {
        let _block = self.orb_trace("gain_block", Some(owner));
        // r7 relic helpers call Creature.gain_block directly.  In particular,
        // Daughter of the Wind's AfterCardPlayed can run after a lethal
        // auto-play has already ended/cleared combat state, and that late
        // block remains visible in the terminal observation.
        if amount <= 0 || self.cr(owner).is_dead() {
            return;
        }
        // relics/common.py `_gain_unpowered_block`: Creature.gain_block, no block modifiers
        // (Shadowmeld must not double relic block).
        let before = self.cr(owner).block;
        self.gain_recorded_block(owner,amount);
        if self.cr(owner).block > before {
            // fire: core/hooks.py after_block_gained requires the actual gained amount.
            self.fire(
                Hook::AfterBlockGained,
                Ev::BlockGained {
                    creature: owner,
                    amount: self.cr(owner).block - before,
                },
                None,
            );
        }
    }

    fn relic_damage_all_enemies_for_player(&mut self, owner: CId, amount: i32) {
        let targets = self.hittable_enemies();
        for target in targets {
            if self.cr(owner).is_dead() {
                break;
            }
            self.plain_damage(Some(owner), target, amount, Props::UNPOWERED, None);
        }
    }

    /// `combat.upgrade_card(card)`: the engine version (consumes the reference/template ids like r7).
    fn relic_upgrade_card(&mut self, k: KRef) {
        self.upgrade_card(k);
    }

    fn relic_random_enemy(&mut self) -> Option<CId> {
        let enemies = self.hittable_enemies();
        if enemies.is_empty() {
            None
        } else {
            let i = self.run.rngs.combat_targets.choice_index(enemies.len());
            Some(enemies[i])
        }
    }

    #[inline]
    fn relic_choice_resolver(id: RelicId, owner: CId) -> Resolver {
        Resolver { src: ChoiceSrc::Relic(id), k: owner as KRef, target: None, step: 0, arg: 0 }
    }

    pub(crate) fn relic_exhaust_listener(&mut self, r: usize, card: KRef, ethereal: bool) {
        if let Some(run) = catalog::get(self.run.relics[r].id).attributed_exhaust {
            run(self, r, card, ethereal);
        } else {
            self.relic_event(r, Hook::AfterCardExhausted, Ev::Card(card));
        }
    }

    /// Dispatch a single listener; order and snapshots are owned by the hook walker.
    pub(crate) fn relic_event(&mut self, r: usize, hook: Hook, ev: Ev) {
        let id = self.run.relics[r].id;
        let owner = self.run.relics[r].owner;
        if !catalog::get(id).observes_skipped_turns && ev.is_player_side()
            && !self.is_player_taking_turn(owner)
            && matches!(hook, Hook::BeforeSideTurnStart | Hook::AfterSideTurnStart |
                Hook::BeforeTurnEndVeryEarly | Hook::BeforeTurnEndEarly | Hook::BeforeTurnEnd |
                Hook::AfterTurnEnd | Hook::AfterTurnEndLate)
        { return; }
        let turn_start = matches!(hook, Hook::AfterPlayerTurnStartEarly |
            Hook::AfterPlayerTurnStart | Hook::AfterPlayerTurnStartLate);
        // C# callbacks receive the starting player separately from the listener's
        // owner. The concrete relics below all guard player == Owner.
        if (turn_start || matches!(hook, Hook::BeforeHandDraw | Hook::AfterEnergyReset | Hook::AfterEnergyResetLate))
            && matches!(ev, Ev::Creature(player) if player != owner) { return; }
        if owner != PLAYER && !catalog::owner_aware(id) {
            if self.fault.is_none() {
                self.fault_relic = Some(id);
            }
            self.unported("relic owner hooks not ported");
            return;
        }
        (catalog::get(id).event)(self, r, owner, hook, ev);
    }

    pub(crate) fn relic_modify_gold_gained(&mut self, owner: CId, amount: i32) -> i32 {
        let mut bowler = false;
        for r in 0..self.run.relics.len() {
            if self.run.relics[r].owner != owner { continue; }
            if let Some(modifier) = catalog::get(self.run.relics[r].id).gold_gain
                && self.relic_enabled(r) {
                match modifier {
                    catalog::GoldGain::Prevent => return 0,
                    catalog::GoldGain::QuarterBonus => bowler = true,
                }
            }
        }
        // BowlerHat.cs: non-stackable 1.25; PlayerCmd casts only after modifiers.
        if bowler { (i64::from(amount) * 5 / 4) as i32 } else { amount }
    }

    pub(crate) fn relic_damage_additive(
        &mut self, r: usize, owner: CId, dealer: Option<CId>, target: CId,
        props: Props, card: Option<KRef>,
    ) -> i32 {
        let mut fault = None;
        let value = self.query_relic_damage_additive(r, owner, dealer, target, props, card, &mut fault);
        self.apply_query_fault(fault);
        value
    }

    pub(crate) fn query_relic_damage_additive(
        &self,
        r: usize,
        owner: CId,
        dealer: Option<CId>,
        _target: CId,
        props: Props,
        card: Option<KRef>,
        fault: &mut Option<&'static str>,
    ) -> i32 {
        if !self.query_relic_enabled(r, fault) {
            return 0;
        }
        (catalog::get(self.run.relics[r].id).damage_additive)(self, owner, dealer, props, card)
    }

    pub(crate) fn relic_damage_multiplicative(
        &mut self, r: usize, owner: CId, dealer: Option<CId>, target: Option<CId>,
        props: Props, card: Option<KRef>,
    ) -> f64 {
        let mut fault = None;
        let value = self.query_relic_damage_multiplicative(r, owner, dealer, target, props, card, &mut fault);
        self.apply_query_fault(fault);
        value
    }

    pub(crate) fn query_relic_damage_multiplicative(
        &self,
        r: usize,
        owner: CId,
        dealer: Option<CId>,
        target: Option<CId>,
        props: Props,
        card: Option<KRef>,
        fault: &mut Option<&'static str>,
    ) -> f64 {
        if !self.query_relic_enabled(r, fault) { return 1.0; }
        (catalog::get(self.run.relics[r].id).damage_multiplicative)(self, r, owner, dealer, target, props, card)
    }

    pub(crate) fn relic_block_additive(
        &self,
        _r: usize,
        _owner: CId,
        _target: CId,
        _props: Props,
        _card: Option<KRef>,
    ) -> i32 {
        0
    }

    fn relic_owned_minion_card(&self, owner: CId, card: Option<KRef>) -> bool {
        card.is_some_and(|k| self.cards[k as usize].owner == owner
            && self.cards[k as usize].has_tag(CardTag::Minion))
    }

    pub(crate) fn relic_block_multiplicative(
        &mut self, r: usize, owner: CId, target: CId, props: Props, card: Option<KRef>,
    ) -> f64 {
        let mut fault = None;
        let value = self.query_relic_block_multiplicative(r, owner, target, props, card, &mut fault);
        self.apply_query_fault(fault);
        value
    }

    pub(crate) fn query_relic_block_multiplicative(
        &self,
        r: usize,
        owner: CId,
        _target: CId,
        props: Props,
        card: Option<KRef>,
        fault: &mut Option<&'static str>,
    ) -> f64 {
        if !self.query_relic_enabled(r, fault) {
            return 1.0;
        }
        (catalog::get(self.run.relics[r].id).block_multiplicative)(self, r, owner, props, card)
    }

    pub(crate) fn relic_after_modifying_block(&mut self, r: usize, owner: CId, amount: i32, card: Option<KRef>) {
        debug_assert_eq!(self.run.relics[r].owner, owner);
        if !self.relic_enabled(r) || amount <= 0 || card.is_none() {
            return;
        }
        (catalog::get(self.run.relics[r].id).after_modifying_block)(self, r, card)
    }

    pub(crate) fn relic_modify_hand_draw(&mut self, r: usize, owner: CId, draw: i32, late: bool) -> i32 {
        if self.run.relics[r].owner != owner { return draw; }
        if !self.relic_enabled(r) {
            return draw;
        }
        (catalog::get(self.run.relics[r].id).hand_draw)(self, r, owner, draw, late)
    }

    pub(crate) fn relic_modify_max_energy(&mut self, r: usize, owner: CId, energy: i32) -> i32 {
        if self.run.relics[r].owner != owner { return energy; }
        if !self.relic_enabled(r) { return energy; }
        (catalog::get(self.run.relics[r].id).max_energy)(self, r, owner, energy)
    }

    /// `late`: C# TryModifyEnergyCostInCombat (Spiked Gauntlets) vs ...Late (Brilliant Scarf).
    pub(crate) fn relic_modify_card_cost(&mut self, r: usize, owner: CId, k: KRef, cost: i32, late: bool) -> i32 {
        let mut fault = None;
        let value = self.query_relic_modify_card_cost(r, owner, k, cost, late, &mut fault);
        self.apply_query_fault(fault);
        value
    }

    pub(crate) fn query_relic_modify_card_cost(&self, r: usize, owner: CId, k: KRef, cost: i32, late: bool,
        fault: &mut Option<&'static str>) -> i32 {
        if !self.query_relic_enabled(r, fault) { return cost; }
        (catalog::get(self.run.relics[r].id).energy_cost)(self, r, owner, k, cost, late)
    }

    pub(crate) fn relic_modify_star_cost(&mut self, r: usize, owner: CId, k: KRef, cost: i32) -> i32 {
        let mut fault = None;
        let value = self.query_relic_modify_star_cost(r, owner, k, cost, &mut fault);
        self.apply_query_fault(fault);
        value
    }

    pub(crate) fn query_relic_modify_star_cost(&self, r: usize, owner: CId, k: KRef, cost: i32,
        fault: &mut Option<&'static str>) -> i32 {
        if !self.query_relic_enabled(r, fault) {
            return cost;
        }
        (catalog::get(self.run.relics[r].id).star_cost)(self, r, owner, k, cost)
    }

    pub(crate) fn resolve_relic_choice(&mut self, resolver: Resolver, selected: &[KRef]) -> bool {
        let ChoiceSrc::Relic(id) = resolver.src else {
            return false;
        };
        let Some(resolve) = catalog::get(id).choice else { return false; };
        resolve(self, resolver.k as CId, selected);
        true
    }

    pub(crate) fn relic_power_given_additive(&mut self, r: usize, giver: Option<CId>, id: PowerId) -> i32 {
        let mut fault = None;
        let amount = self.query_relic_power_given_additive(r, giver, id, &mut fault);
        self.apply_query_fault(fault);
        amount
    }

    pub(crate) fn relic_modify_power_amount_given(
        &mut self,
        r: usize,
        owner: CId,
        id: PowerId,
        amount: i32,
        _target: CId,
        source: Option<KRef>,
    ) -> i32 {
        let mut fault = None;
        let amount = self.query_relic_modify_power_amount_given(r, owner, id, amount, source, &mut fault);
        self.apply_query_fault(fault);
        amount
    }

    pub(crate) fn relic_should_play(&mut self, r: usize, owner: CId, k: KRef) -> Option<bool> {
        let mut fault = None;
        let value = self.query_relic_should_play(r, owner, k, &mut fault);
        self.apply_query_fault(fault);
        value
    }

    pub(crate) fn query_relic_should_play(&self, r: usize, owner: CId, k: KRef,
        fault: &mut Option<&'static str>) -> Option<bool> {
        if !self.query_relic_enabled(r, fault) { return None; }
        (catalog::get(self.run.relics[r].id).should_play)(self, owner, k)
    }

    pub(crate) fn relic_should_draw(&mut self, r: usize, owner: CId, from_hand_draw: bool) -> Option<bool> {
        if self.run.relics[r].owner != owner { return None; }
        if !self.relic_enabled(r) { return None; }
        (catalog::get(self.run.relics[r].id).should_draw)(self, from_hand_draw)
    }

    pub(crate) fn relic_should_reset_energy(&mut self, r: usize, owner: CId) -> Option<bool> {
        if self.run.relics[r].owner != owner { return None; }
        if !self.relic_enabled(r) { return None; }
        (catalog::get(self.run.relics[r].id).should_reset_energy)(self, owner)
    }

    pub(crate) fn relic_modify_hp_lost(
        &mut self, r: usize, owner: CId, amount: i32, target: CId, dealer: Option<CId>, props: Props,
    ) -> i32 {
        if !self.relic_enabled(r) { return amount; }
        (catalog::get(self.run.relics[r].id).hp_lost)(self, r, owner, amount, target)
    }

    pub(crate) fn relic_should_clear_block(&mut self, r: usize, owner: CId, creature: CId) -> Option<bool> {
        // SturdyClamp.cs ShouldClearBlock guards creature == Owner.Creature.
        if !self.relic_enabled(r) { return None; }
        (catalog::get(self.run.relics[r].id).should_clear_block)(self, owner, creature)
    }

    pub(crate) fn relic_should_flush(&mut self, r: usize, owner: CId) -> Option<bool> {
        if self.run.relics[r].owner != owner { return None; }
        if !self.relic_enabled(r) { return None; }
        (catalog::get(self.run.relics[r].id).should_flush)(self)
    }

    pub(crate) fn fire_relic_after_death(&mut self, dead: CId, source: Option<KRef>) {
        for r in 0..self.run.relics.len() {
            // GremlinHorn.cs AfterDeath ignores wasRemovalPrevented and checks
            // target.Side != Owner.Creature.Side, not kill credit/card ownership.
            let owner = self.run.relics[r].owner;
            if self.cr(dead).side != self.cr(owner).side
                && let Some(run) = catalog::get(self.run.relics[r].id).enemy_death
                && self.relic_enabled(r) && self.players[owner].hooks_active {
                run(self, owner, source);
            }
        }
    }

    pub(crate) fn fire_relic_after_card_discarded(&mut self, k: KRef) {
        // Models/Relics/Tingsha.cs:18 and ToughBandages.cs:20:
        // the discarded card belongs to Owner, whose side must be current.
        let owner = self.cards[k as usize].owner;
        if self.cr(owner).side != self.side { return; }
        for r in 0..self.run.relics.len() {
            if self.run.relics[r].owner != owner || !self.relic_enabled(r) { continue; }
            (catalog::get(self.run.relics[r].id).discard)(self, owner);
        }
    }

    pub(crate) fn fire_relic_after_shuffle(&mut self, owner: CId) {
        for r in 0..self.run.relics.len() {
            if let Some(after_shuffle) = catalog::get(self.run.relics[r].id).shuffle
                && self.run.relics[r].owner == owner && self.relic_enabled(r) {
                after_shuffle(self, r, owner);
            }
        }
    }

    pub(crate) fn fire_relic_after_potion_used(&mut self, owner: CId, _potion: PotionId, _target: Option<CId>) {
        if self.is_over { return; }
        for r in 0..self.run.relics.len() {
            if let Some(after_use) = catalog::get(self.run.relics[r].id).potion_used
                && self.relic_enabled(r) {
                after_use(self, r, owner);
            }
        }
    }

}

impl Ev {
    #[inline]
    pub(crate) fn is_player_side(self) -> bool {
        matches!(self, Ev::Side(Side::Player))
    }
}
