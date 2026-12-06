//! r7 `core/hooks.py` dispatch: powers (all creatures, insertion order) then relics.
//!
//! Python calls every hook on every listener and most bodies are the PowerInstance no-op
//! defaults. Here a power is only called when its class overrides the hook (`PowerMeta.hooks`,
//! generated from r7), so a loop over powers that do not listen costs one bit test each.
//! A listening `(power, hook)` pair without a Rust body marks the combat unported.

use crate::card::{CardAffliction, CId, KRef};
use crate::combat::{Combat, EndReward, MAX_HAND_SIZE, PLAYER, PileKind, PilePos, Props};
use crate::creature::{PRef, Side};
use crate::powers::*;
use crate::relics::relic_hook_mask;
use crate::tables::*;
use arrayvec::ArrayVec;
use smallvec::SmallVec;

pub(crate) mod fool_dispatch;
mod power_catalog;
#[cfg(test)]
mod engine_tests;
#[cfg(test)]
mod b0113_dispatch_tests;
#[cfg(test)]
mod enemy_move_death_tests;
#[cfg(test)]
mod smog_tests;
#[cfg(test)]
mod turn_end_tests;
#[cfg(test)]
mod ending_auto_pre_play_tests;
#[cfg(test)]
mod owner_review_tests;
#[cfg(test)]
mod relic_group_two_tests;
#[cfg(test)]
mod relic_group_three_tests;
#[cfg(test)]
mod painful_stabs_death_tests;
#[cfg(test)]
mod relic_group_four_tests;
#[cfg(test)]
mod relic_group_five_tests;
#[cfg(test)]
mod relic_group_six_tests;
#[cfg(test)]
mod potion_relic_owner_tests;
#[cfg(test)]
mod relic_group_seven_tests;
#[cfg(test)]
mod relic_group_eight_tests;
#[cfg(test)]
mod relic_group_nine_tests;
#[cfg(test)]
mod relic_wide01_a_tests;
#[cfg(test)]
mod relic_wide02_a_tests;
#[cfg(test)]
mod relic_wide03_a_tests;
#[cfg(test)]
mod relic_review_a_tests;
#[cfg(test)]
mod relic_wide04_a_tests;
#[cfg(test)]
mod relic_dispatch_review_a_tests;
#[cfg(test)]
mod relic_stomp_capture_a_tests;
#[cfg(test)]
mod relic_wide05_a_tests;
#[cfg(test)]
mod relic_unlock_review_a_tests;
#[cfg(test)]
mod relic_wide06_a_tests;
#[cfg(test)]
mod relic_wide07_a_tests;
#[cfg(test)]
mod relic_wide08_a_tests;
#[cfg(test)]
mod relic_wide09_a_tests;
#[cfg(test)]
mod relic_wide10_a_tests;
#[cfg(test)]
mod relic_wide11_a_tests;
#[cfg(test)]
mod relic_sz01_a_tests;
#[cfg(test)]
mod relic_sz02_a_tests;
#[cfg(test)]
mod relic_batch_one_b_tests;
#[cfg(test)]
mod relic_batch_two_b_tests;
#[cfg(test)]
mod relic_batch_one_h_tests;
#[cfg(test)]
mod relic_batch_two_h_tests;
#[cfg(test)]
mod relic_batch_three_h_tests;
#[cfg(test)]
mod relic_batch_four_h_tests;
#[cfg(test)]
mod relic_batch_five_h_tests;
#[cfg(test)]
mod relic_batch_one_c_tests;
#[cfg(test)]
mod relic_batch_three_b_tests;
#[cfg(test)]
mod relic_batch_four_b_tests;
#[cfg(test)]
mod relic_batch_five_b_tests;
#[cfg(test)]
mod relic_batch_six_b_tests;
#[cfg(test)]
mod relic_batch_seven_b_tests;
#[cfg(test)]
mod relic_batch_eight_b_tests;
#[cfg(test)]
mod relic_batch_nine_b_tests;
#[cfg(test)]
mod relic_batch_ten_b_tests;
#[cfg(test)]
mod relic_batch_eleven_b_tests;
#[cfg(test)]
mod relic_batch_twelve_b_tests;
#[cfg(test)]
mod relic_batch_thirteen_b_tests;
#[cfg(test)]
mod relic_discard_review_b_tests;

#[derive(Clone, Copy, Debug)]
pub(crate) enum TurnStartListener {
    Power(CId, PRef),
    Relic(usize),
    Monster(CId),
    Card(KRef),
    Affliction(KRef, CardAffliction),
    Enchantment(KRef, crate::identity::EnchantmentId),
}

#[derive(Clone, Debug)]
pub(crate) struct AfterPlayWalk {
    listeners: Vec<TurnStartListener>,
    next: usize,
}

#[derive(Clone, Debug)]
pub(crate) struct DamageReceivedWalk {
    walk: AfterPlayWalk,
    ev: Ev,
    orb_context: Option<crate::between::OrbContext>,
    orb_pending: bool,
    orb_spans: Vec<u64>,
}

#[derive(Clone, Debug)]
pub(crate) struct ExhaustWalk {
    listeners: Vec<TurnStartListener>, next: usize,
    card: KRef, ethereal: bool, joss_modulo: Option<usize>,
}

#[derive(Clone, Debug)]
pub(crate) struct TurnStartWalk {
    owner: CId, tier: usize, loaded: bool,
    listeners: Vec<TurnStartListener>, next: usize,
    hooks: &'static [Hook],
    pub(crate) resume_stage: crate::combat::TurnStage,
}

#[derive(Clone, Debug)]
pub(crate) struct TurnEndWalk {
    auto_post_owner: CId,
    tier: usize,
    loaded: bool,
    listeners: Vec<TurnStartListener>,
    next: usize,
    stampede: Option<(PRef, CId, i32)>,
    /// A parked task finishes only its current seat (tier 0) or callback (tiers 1-3).
    detached: bool,
    resume_stage: crate::combat::TurnStage,
}

/// Arguments of fire-and-forget hooks.
#[derive(Clone, Copy, Debug)]
pub enum Ev {
    None,
    Side(Side),
    Creature(CId),
    HpChanged { creature: CId, delta: i32 },
    PileChanged { card: KRef, old_pile: PileKind, cloned_by: Option<crate::piles::CloneSource> },
    Card(KRef),
    BlockGained {
        creature: CId,
        amount: i32,
    },
    PowerAmount {
        target: CId,
        id: PowerId,
        amount: i32,
        applier: Option<CId>,
        source: Option<KRef>,
        instance: Option<PRef>,
    },
    /// before/after_damage_received and after_damage_given. `amount` is r7 `damage` (the hit
    /// for before_damage_received, unblocked/HP loss for the after-hooks); `total_damage` is the
    /// post-modifier hit before block; `was_block_broken` feeds relic listeners.
    Damage {
        target: CId,
        dealer: Option<CId>,
        card_source: Option<KRef>,
        amount: i32,
        total_damage: i32,
        blocked_damage: i32,
        props: Props,
        was_block_broken: bool,
    },
    /// after_card_generated_for_combat(card, added_by_player).
    Generated { card: KRef, by_player: bool, creator: Option<CId> },
    /// on_stars_gained / on_stars_spent(owner, stars).
    Stars { owner: CId, amount: i32 },
    /// after_energy_spent(card, amount).
    EnergySpent { card: KRef, amount: i32 },
    /// after_forge(amount, forger, source card).
    Forge { forger: CId, amount: i32, source: Option<KRef>, from_hammer_time: bool },
    /// C# Hook.AfterSummon(summoner, modified amount).
    Summon { owner: CId, amount: i32 },
    /// after_attack `AttackContext` fields needed by power listeners.
    Attack {
        attacker: Option<CId>,
        target: Option<CId>,
        props: Props,
        card: Option<KRef>,
    },
}

#[cfg(test)]
mod application_order_tests;

impl Combat {
    pub(crate) fn start_after_play_walk(&self) -> AfterPlayWalk {
        self.start_listener_walk(Hook::AfterCardPlayed)
    }

    fn start_listener_walk(&self, hook: Hook) -> AfterPlayWalk {
        let mut listeners = Vec::new();
        for owner in self.all_creatures() {
            listeners.extend(self.listeners_of(owner, hook)
                .into_iter().map(|p| TurnStartListener::Power(owner, p)));
            if self.players.is_player(owner) {
                listeners.extend(self.run.relics.iter().enumerate().filter(|(_, relic)|
                    relic.owner == owner && relic.enabled && self.players[owner].hooks_active
                        && relic_hook_mask(relic.id) & (1u128 << hook as u32) != 0)
                    .map(|(r, _)| TurnStartListener::Relic(r)));
            }
        }
        AfterPlayWalk { listeners, next: 0 }
    }

    pub(crate) fn resume_after_play_walk(&mut self, walk: &mut AfterPlayWalk, card: KRef) -> bool {
        self.resume_listener_walk(walk, Hook::AfterCardPlayed, Ev::Card(card))
    }

    fn resume_listener_walk(&mut self, walk: &mut AfterPlayWalk, hook: Hook, ev: Ev) -> bool {
        // Hooks/Hook.cs:195-209 awaits each listener, then its caller.
        while let Some(listener) = walk.listeners.get(walk.next).copied() {
            walk.next += 1;
            match listener {
                TurnStartListener::Power(owner, p) => {
                    if self.cr(owner).power_list().contains(&p) {
                        self.power_event(p, owner, hook, ev);
                    }
                }
                TurnStartListener::Relic(r) => {
                    if self.run.relics[r].enabled && self.players[self.run.relics[r].owner].hooks_active {
                        self.relic_event(r, hook, ev);
                    }
                }
                _ => unreachable!(),
            }
            if self.pending_choice.is_some() || self.fault.is_some() { return false; }
        }
        true
    }

    pub(crate) fn resume_damage_received_walk(&mut self, frame: &mut DamageReceivedWalk) -> bool {
        let _context = self.restore_orb_context(if frame.orb_pending { frame.orb_context } else { None },
            if frame.orb_pending { &frame.orb_spans } else { &[] });
        let completed = self.resume_listener_walk(&mut frame.walk, Hook::AfterDamageReceived, frame.ev);
        if !completed && !frame.orb_pending {
            frame.orb_spans = self.suspend_orb_context(frame.orb_context);
            frame.orb_pending = true;
        } else if completed && frame.orb_pending {
            self.finish_orb_context(&frame.orb_spans, "end");
            frame.orb_pending = false;
        }
        completed
    }

    pub(crate) fn cancel_damage_received_walk(&mut self, frame: DamageReceivedWalk) {
        if frame.orb_pending { self.finish_orb_context(&frame.orb_spans, "cancel"); }
    }

    /// C# Hook.ModifySummonAmount. The audited C# has no overrides; unknown exported
    /// listeners still fail closed rather than silently bypassing a future modifier.
    pub(crate) fn modify_summon_amount(&mut self, _owner: CId, amount: i32, _source: Option<KRef>) -> i32 {
        for c in self.all_creatures() {
            if !self.listeners_of(c, Hook::ModifySummonAmount).is_empty() {
                self.unported("modify_summon_amount");
            }
        }
        for r in &self.run.relics {
            if relic_hook_mask(r.id) & (1u128 << Hook::ModifySummonAmount as u32) != 0 {
                self.unported("relic modify_summon_amount");
                break;
            }
        }
        amount
    }

    /// powers/*.py `before_damage_received(owner, target, dealer, damage, props)`.
    fn power_before_damage_received(&mut self, p: PRef, owner: CId, target: CId, dealer: Option<CId>,
                                    _damage: i32, props: Props, _card_source: Option<KRef>) {
        match power_catalog::get(self.powers[p as usize].id).before_damage_received {
            Some(run) => run(self, p, owner, target, dealer, props),
            None => self.unported("power before_damage_received"),
        }
    }
}

impl Combat {
    /// Snapshot of `(owner, power)` listeners for `hook`, taken creature by creature like
    /// r7's `_iter_power_listeners` generator (each creature's list is copied when reached).
    #[inline]
    fn listeners_of(&self, c: CId, hook: Hook) -> SmallVec<[PRef; 32]> {
        let bit = 1u128 << hook as u32;
        let cr = self.cr(c);
        let mut out = SmallVec::new();
        // C# CombatState.IsModelValidForHooks after Player.DeactivateHooks.
        if self.players.is_player(c) && !self.players[c].hooks_active {
            return out;
        }
        if cr.hook_mask & bit == 0 {
            return out;
        }
        // CombatState.IterateHookListeners walks Creature.Powers in application order,
        // interleaving instanced repeats with other power classes.
        for p in cr.power_list() {
            if power_meta(self.powers[p as usize].id).hooks & bit != 0 {
                out.push(p);
            }
        }
        out
    }

    /// Generic fire-and-forget hook over powers then relics; `owner_filter` mirrors the
    /// `if owner is drawing_owner` checks of the r7 dispatcher.
    pub fn fire(&mut self, hook: Hook, ev: Ev, owner_filter: Option<CId>) {
        // Listeners await their own commands, not the hooked code's AttackCommand.
        self.in_attack_scope(|c| c.fire_listeners(hook, ev, owner_filter));
    }

    fn fire_listeners(&mut self, hook: Hook, ev: Ev, owner_filter: Option<CId>) {
        if hook == Hook::AfterDamageReceived && owner_filter.is_none() {
            // Hook.cs:306-322 awaits each listener before continuing the hit.
            let mut frame = DamageReceivedWalk { walk: self.start_listener_walk(hook), ev,
                orb_context: self.current_orb_context(), orb_pending: false, orb_spans: Vec::new() };
            if !self.resume_damage_received_walk(&mut frame) {
                self.pending_damage_walks.push((self.pending_play.len(), frame));
            }
            return;
        }
        // Hook.cs checks once at this tier's entry. A started listener loop
        // still finishes its snapshot if an earlier callback makes combat ending.
        if hook == Hook::AfterAutoPrePlayPhaseEntered && self.is_over_or_ending() { return; }
        // AttackCommand.Execute records CreatureAttacked before dispatching AfterAttack.
        if hook == Hook::AfterAttack && let Ev::Attack { attacker: Some(actor), .. } = ev {
            self.hist.attacked_this_turn.push(actor);
        }
        // Game order (CombatState.IterateHookListeners, CombatState.cs:272): per creature, its
        // powers, then for the player its relics.
        for c in self.all_creatures() {
            if owner_filter.is_some_and(|o| o != c) {
                continue;
            }
            for p in self.listeners_of(c, hook) {
                self.power_event(p, c, hook, ev);
                if self.fault.is_some() { return; }
            }
            if self.players.is_player(c) {
                self.fire_relics_for_owner(hook, ev, Some(c));
                if self.fault.is_some() { return; }
            }
        }
        if hook == Hook::AfterAttack && let Ev::Attack { attacker, .. } = ev {
            self.fire_card_after_attack(attacker);
        }
    }

    pub fn fire_relics(&mut self, hook: Hook, ev: Ev) {
        self.fire_relics_for_owner(hook, ev, None);
    }

    fn fire_relics_for_owner(&mut self, hook: Hook, ev: Ev, owner: Option<CId>) {
        let bit = 1u128 << hook as u32;
        let listeners:Vec<_>=self.run.relics.iter().enumerate().filter(|(_,relic)|
            relic.enabled && self.players[relic.owner].hooks_active
                && owner.is_none_or(|o|relic.owner==o) && relic_hook_mask(relic.id)&bit!=0)
            .map(|(r,_)|r).collect();
        for r in listeners {
            let relic = &self.run.relics[r];
            // Hook.AfterCombatEnd iterates a materialized listener list.
            // ToyBox melting a later relic must not cancel that relic's reset.
            if hook == Hook::AfterCombatEnd || (relic.enabled && self.players[relic.owner].hooks_active) {
                if hook == Hook::AfterAutoPrePlayPhaseEntered
                    && matches!(ev, Ev::Creature(player) if player != relic.owner) {
                    continue; // concrete HistoryCourse callback is an immediate no-op
                }
                if matches!(hook, Hook::AfterPlayerTurnStartEarly | Hook::AfterPlayerTurnStart | Hook::AfterPlayerTurnStartLate | Hook::AfterAutoPrePlayPhaseEntered)
                    && self.pending_choice.is_some()
                {
                    self.unported("AfterPlayerTurnStart listener continuation while choice is pending");
                    return;
                }
                self.relic_event(r, hook, ev);
            }
        }
    }

    /// Power bodies of fire-and-forget hooks.
    fn power_event(&mut self, p: PRef, owner: CId, hook: Hook, ev: Ev) {
        // 0.113.0 Fool powers receive the side-turn participants explicitly
        // (Hook.BeforeSideTurnStart/AfterSideTurnEnd); only IsModelValidForHooks applies here.
        if fool_dispatch::is_fool_power(self.powers[p as usize].id) {
            if !(self.players.is_player(owner) && !self.players[owner].hooks_active) {
                self.fool_power_event(p, owner, hook, ev);
            }
            return;
        }
        if matches!(ev, Ev::Side(Side::Player)) && self.players.is_player(owner)
            && !self.is_player_taking_turn(owner)
            && matches!(hook, Hook::BeforeSideTurnStart | Hook::AfterSideTurnStart |
                Hook::BeforeTurnEndVeryEarly | Hook::BeforeTurnEndEarly | Hook::BeforeTurnEnd |
                Hook::AfterTurnEnd | Hook::AfterTurnEndLate)
        {
            return;
        }
        if hook == Hook::AfterAutoPrePlayPhaseEntered
            && matches!(ev, Ev::Creature(player) if player != owner) {
            return; // Mayhem is owner-scoped
        }
        // C# awaits each AfterPlayerTurnStart callback. Until the resumable
        // listener/seat scheduler is ported, never execute a later callback
        // against an unresolved selector (even a non-choice callback).
        if matches!(hook, Hook::AfterPlayerTurnStartEarly | Hook::AfterPlayerTurnStart | Hook::AfterPlayerTurnStartLate | Hook::AfterAutoPrePlayPhaseEntered)
            && self.pending_choice.is_some() {
            self.unported("AfterPlayerTurnStart listener continuation while choice is pending");
            return;
        }
        // C# CombatState.IsModelValidForHooks is rechecked for each callback:
        // an earlier callback in the snapshot can kill and deactivate this player.
        if self.players.is_player(owner) && !self.players[owner].hooks_active {
            return;
        }
        match hook {
            Hook::AfterAutoPrePlayPhaseEntered => {
                if let Some(run) = power_catalog::get(self.powers[p as usize].id).auto_pre_play {
                    run(self, p, owner, ev);
                } else { self.unported("power auto-pre-play phase"); }
            }
            Hook::BeforeSideTurnStart => {
                let Ev::Side(side) = ev else {
                    self.unported("before_side_turn_start args");
                    return;
                };
                self.power_before_side_turn_start(p, owner, side);
            }
            Hook::BeforeTurnEndVeryEarly => {
                let Ev::Side(side) = ev else {
                    self.unported("before_turn_end_very_early args");
                    return;
                };
                self.power_before_turn_end_very_early(p, owner, side);
            }
            Hook::BeforeTurnEndEarly => {
                let Ev::Side(side) = ev else {
                    self.unported("before_turn_end_early args");
                    return;
                };
                self.power_before_turn_end_early(p, owner, side);
            }
            Hook::BeforeTurnEnd => {
                let Ev::Side(side) = ev else {
                    self.unported("before_turn_end args");
                    return;
                };
                self.power_before_turn_end(p, owner, side);
            }
            Hook::AfterSideTurnStart => {
                let Ev::Side(side) = ev else {
                    self.unported("after_side_turn_start args");
                    return;
                };
                self.power_after_side_turn_start(p, owner, side);
            }
            Hook::AfterTurnEnd => {
                let Ev::Side(side) = ev else {
                    self.unported("after_turn_end args");
                    return;
                };
                self.power_after_turn_end(p, owner, side);
            }
            Hook::AfterTurnEndLate => {
                let Ev::Side(side) = ev else {
                    self.unported("after_turn_end_late args");
                    return;
                };
                self.power_after_turn_end_late(p, owner, side);
            }
            Hook::AfterCardPlayed => {
                let Ev::Card(k) = ev else {
                    self.unported("after_card_played args");
                    return;
                };
                self.power_after_card_played(p, owner, k);
            }
            Hook::AfterCardEnteredCombat => {
                let Ev::Card(k) = ev else {
                    self.unported("after_card_entered_combat args");
                    return;
                };
                self.power_after_card_entered_combat(p, owner, k);
            }
            Hook::OnCardDrawn => {
                let Ev::Card(k) = ev else {
                    self.unported("on_card_drawn args");
                    return;
                };
                self.power_on_card_drawn(p, owner, k);
            }
            Hook::BeforeCardPlayed => {
                let Ev::Card(k) = ev else {
                    self.unported("before_card_played args");
                    return;
                };
                self.power_before_card_played(p, owner, k);
            }
            Hook::BeforePotionUsed => {
                self.power_before_potion_used(p, owner);
            }
            Hook::AfterCardExhausted => {
                let Ev::Card(k) = ev else {
                    self.unported("after_card_exhausted args");
                    return;
                };
                self.power_after_card_exhausted(p, owner, k, false);
            }
            Hook::AfterEnergyReset => {
                let Ev::Creature(reset_owner) = ev else {
                    self.unported("after_energy_reset args");
                    return;
                };
                self.power_after_energy_reset(p, owner, reset_owner);
            }
            Hook::AfterPowerAmountChanged => {
                let Ev::PowerAmount {
                    target,
                    id,
                    amount,
                    applier,
                    source,
                    ..
                } = ev
                else {
                    self.unported("after_power_amount_changed args");
                    return;
                };
                self.power_after_power_amount_changed(
                    p, owner, target, id, amount, applier, source,
                );
            }
            Hook::BeforeCombatStart => {
                self.power_before_combat_start(p, owner);
            }
            Hook::AfterCurrentHpChanged => {
                let Ev::HpChanged { creature, delta } = ev else {
                    self.unported("after_current_hp_changed args");
                    return;
                };
                if let Some(run) = power_catalog::get(self.powers[p as usize].id).hp_changed {
                    run(self, p, owner, creature, delta);
                } else { self.unported("after_current_hp_changed"); }
            }
            Hook::AfterCombatEnd => {
                self.power_after_combat_end(p, owner);
            }
            Hook::AfterBlockGained => {
                let Ev::BlockGained { creature, amount } = ev else {
                    self.unported("after_block_gained args");
                    return;
                };
                self.power_after_block_gained(p, owner, creature, amount);
            }
            Hook::AfterBlockCleared => {
                let Ev::Creature(creature) = ev else {
                    self.unported("after_block_cleared args");
                    return;
                };
                self.power_after_block_cleared(p, owner, creature);
            }
            Hook::BeforeDamageReceived => {
                let Ev::Damage { target, dealer, amount: damage, props, card_source, .. } = ev else {
                    self.unported("before_damage_received args");
                    return;
                };
                self.power_before_damage_received(p, owner, target, dealer, damage, props, card_source);
            }
            Hook::AfterDamageReceived => {
                let Ev::Damage { target, dealer, amount: damage, total_damage, blocked_damage, props, .. } = ev else {
                    self.unported("after_damage_received args");
                    return;
                };
                self.power_after_damage_received(
                    p, owner, target, dealer, damage, total_damage, blocked_damage, props,
                );
            }
            Hook::AfterDamageGiven => {
                let Ev::Damage { target, dealer, amount: damage, total_damage, props, .. } = ev else {
                    self.unported("after_damage_given args");
                    return;
                };
                self.power_after_damage_given(
                    p, owner, target, dealer, damage, total_damage, props,
                );
            }
            Hook::BeforeAttack => {
                let Ev::Attack { attacker, target, props, card } = ev else {
                    self.unported("before_attack args");
                    return;
                };
                self.power_before_attack(p, owner, attacker, target, props, card);
            }
            Hook::AfterAttack => {
                let Ev::Attack { attacker, target, props, card } = ev else {
                    self.unported("after_attack args");
                    return;
                };
                self.power_after_attack(p, owner, attacker, target, props, card);
            }
            Hook::AfterPlayerTurnStart => {
                let Ev::Creature(turn_owner) = ev else {
                    self.unported("after_player_turn_start args");
                    return;
                };
                self.power_after_player_turn_start(p, owner, turn_owner);
            }
            Hook::BeforeHandDraw => {
                let Ev::Creature(turn_owner) = ev else {
                    self.unported("before_hand_draw args");
                    return;
                };
                self.power_before_hand_draw(p, owner, turn_owner);
            }
            // c2: core/hooks.py fire_after_card_generated_for_combat (powers)
            Hook::AfterCardGeneratedForCombat => {
                let Ev::Generated { card, creator, .. } = ev else {
                    self.unported("after_card_generated_for_combat args");
                    return;
                };
                if let Some(run) = power_catalog::get(self.powers[p as usize].id).after_card_generated {
                    run(self, p, owner, card, creator);
                } else if !self.defect_after_card_generated(p, owner, card, creator)
                    && !self.regent_after_card_generated(p, owner, creator)
                {
                    self.unported("power after_card_generated_for_combat");
                }
            }
            Hook::OnStarsGained | Hook::OnStarsSpent | Hook::AfterForge | Hook::AfterEnergySpent => {
                if !self.regent_power_event(p, owner, hook, ev) {
                    self.unported("regent power hook");
                }
            }
            _ => self.unported("power hook"),
        }
    }

    fn power_before_side_turn_start(&mut self, p: PRef, owner: CId, side: Side) {
        match power_catalog::get(self.powers[p as usize].id).before_side_turn_start {
            Some(run) => run(self, p, owner, side),
            None => {
                if !self.defect_before_side_turn_start(p, owner, side) {
                    self.unported("before_side_turn_start");
                }
            },
        }
    }

    fn power_before_turn_end_very_early(&mut self, p: PRef, owner: CId, side: Side) {
        match power_catalog::get(self.powers[p as usize].id).before_turn_end_very_early {
            Some(run) => run(self, p, owner, side),
            None => self.unported("before_turn_end_very_early"),
        }
    }

    fn power_before_turn_end_early(&mut self, p: PRef, owner: CId, side: Side) {
        match power_catalog::get(self.powers[p as usize].id).before_turn_end_early {
            Some(run) => run(self, p, owner, side),
            None => self.unported("before_turn_end_early"),
        }
    }

    fn power_before_turn_end(&mut self, p: PRef, owner: CId, side: Side) {
        match power_catalog::get(self.powers[p as usize].id).before_turn_end {
            Some(run) => run(self, p, owner, side),
            None => {
                if !self.defect_before_turn_end(p, owner, side) {
                    self.unported("before_turn_end");
                }
            },
        }
    }

    fn power_after_side_turn_start(&mut self, p: PRef, owner: CId, side: Side) {
        match power_catalog::get(self.powers[p as usize].id).after_side_turn_start {
            Some(run) => run(self, p, owner, side),
            None => {
                if !self.defect_after_side_turn_start(p, owner, side)
                    && !self.regent_after_side_turn_start(p, owner, side)
                {
                    self.unported("after_side_turn_start");
                }
            },
        }
    }

    fn power_after_turn_end(&mut self, p: PRef, owner: CId, side: Side) {
        match power_catalog::get(self.powers[p as usize].id).after_turn_end {
            Some(run) => run(self, p, owner, side),
            None => {
                if !self.chars_after_turn_end(p, owner, side)
                    && !self.defect_after_turn_end(p, owner, side)
                    && !self.regent_after_turn_end(p, owner, side)
                {
                    self.unported("after_turn_end");
                }
            },
        }
    }

    fn clear_power_affliction(
        &mut self,
        owner: CId,
        affliction: CardAffliction,
        clear_hex_ethereal: bool,
    ) {
        for k in self.pile_cards(owner) {
            if self.cards[k as usize].owner != owner {
                continue;
            }
            if clear_hex_ethereal && self.cards[k as usize].cv.affliction_added_ethereal {
                self.cards[k as usize].keywords &= !KW_ETHEREAL;
                self.cards[k as usize].cv.affliction_added_ethereal = false;
            }
            if self.cards[k as usize].cv.affliction == Some(affliction) {
                self.cards[k as usize].cv.affliction = None;
                self.cards[k as usize].cv.affliction_amount = 0;
                if affliction == CardAffliction::Bound {
                    self.cards[k as usize].bound = false;
                }
            }
        }
    }

    fn power_on_card_drawn(&mut self, p: PRef, owner: CId, k: KRef) {
        match power_catalog::get(self.powers[p as usize].id).on_card_drawn {
            Some(run) => run(self, p, owner, k),
            None => {
                if !self.defect_on_card_drawn(p, owner, k) {
                    self.unported("on_card_drawn");
                }
            },
        }
    }

    fn power_before_combat_start(&mut self, p: PRef, _owner: CId) {
        match power_catalog::get(self.powers[p as usize].id).before_combat_start {
            Some(run) => run(self, p),
            None => self.unported("before_combat_start"),
        }
    }

    fn power_before_card_played(&mut self, p: PRef, owner: CId, k: KRef) {
        match power_catalog::get(self.powers[p as usize].id).before_card_played {
            Some(run) => run(self, p, owner, k),
            None => {
                if !self.defect_before_card_played(p, owner, k)
                    && !self.regent_before_card_played(p, owner, k)
                {
                    self.unported("before_card_played");
                }
            },
        }
    }

    fn power_before_potion_used(&mut self, p: PRef, owner: CId) {
        match power_catalog::get(self.powers[p as usize].id).before_potion_used {
            Some(run) => run(self, p, owner),
            None => self.unported("before_potion_used"),
        }
    }

    fn power_after_turn_end_late(&mut self, p: PRef, owner: CId, side: Side) {
        match power_catalog::get(self.powers[p as usize].id).after_turn_end_late {
            Some(run) => run(self, p, owner, side),
            None => self.unported("after_turn_end_late"),
        }
    }

    fn power_after_card_played(&mut self, p: PRef, owner: CId, k: KRef) {
        match power_catalog::get(self.powers[p as usize].id).after_card_played {
            Some(run) => run(self, p, owner, k),
            None => {
                if !self.defect_after_card_played(p, owner, k)
                    && !self.regent_after_card_played(p, owner, k)
                {
                    self.unported("after_card_played");
                }
            },
        }
    }

    fn power_after_card_entered_combat(&mut self, p: PRef, _owner: CId, k: KRef) {
        match power_catalog::get(self.powers[p as usize].id).after_card_entered_combat {
            Some(run) => run(self, p, _owner, k),
            None => self.unported("after_card_entered_combat"),
        }
    }

    fn power_after_card_exhausted(
        &mut self,
        p: PRef,
        owner: CId,
        k: KRef,
        exhausted_by_ethereal: bool,
    ) {
        match power_catalog::get(self.powers[p as usize].id).after_card_exhausted {
            Some(run) => run(self, p, owner, k, exhausted_by_ethereal),
            None => self.unported("after_card_exhausted"),
        }
    }

    /// Card listeners fire in flow.rs first, followed by power listeners and relics.
    /// exhausted_by_ethereal mirrors r7's temporary card combat-var marker.
    pub(crate) fn fire_power_relic_after_card_exhausted(
        &mut self,
        k: KRef,
        exhausted_by_ethereal: bool,
    ) {
        // Hook.IterateCombatHookListeners rejects NEW snapshots while
        // IsOverOrEnding && !IsStarting. CombatManager.StartCombat clears
        // IsStarting before BeforeCombatStart; combat_started is set at that
        // same boundary here. Never recheck inside a suspended snapshot.
        if self.combat_started && self.is_over_or_ending() { return; }
        let mut listeners = Vec::new();
        for owner in self.all_creatures() {
            listeners.extend(self.listeners_of(owner, Hook::AfterCardExhausted)
                .into_iter().map(|p| TurnStartListener::Power(owner, p)));
            if self.players.is_player(owner) {
                listeners.extend(self.run.relics.iter().enumerate().filter(|(_, r)|
                    r.owner == owner && r.enabled && self.players[owner].hooks_active
                    && relic_hook_mask(r.id) & (1u128 << Hook::AfterCardExhausted as u32) != 0)
                    .map(|(r, _)| TurnStartListener::Relic(r)));
            }
        }
        let mut walk = ExhaustWalk { listeners, next: 0, card: k,
            ethereal: exhausted_by_ethereal, joss_modulo: None };
        if !self.resume_exhaust_walk(&mut walk) {
            self.pending_exhaust_walks.push((self.pending_play.len(), walk));
        }
    }

    pub(crate) fn resume_exhaust_walk(&mut self, walk: &mut ExhaustWalk) -> bool {
        // Hook.cs:164-174 awaits listeners in order. JossPaper.cs:128 already
        // took its remainder before the (possibly suspended) Draw.
        walk.joss_modulo = None;
        while let Some(listener) = walk.listeners.get(walk.next).copied() {
            walk.next += 1;
            match listener {
                TurnStartListener::Power(owner, p) => {
                    if self.cr(owner).power_list().contains(&p) {
                        self.power_after_card_exhausted(p, owner, walk.card, walk.ethereal);
                    }
                }
                TurnStartListener::Relic(r) => {
                    if !self.run.relics[r].enabled { continue; }
                    self.relic_exhaust_listener(r, walk.card, walk.ethereal);
                }
                _ => unreachable!(),
            }
            if self.pending_choice.is_some() || self.fault.is_some() { return false; }
        }
        true
    }

    fn power_after_energy_reset(&mut self, p: PRef, owner: CId, reset_owner: CId) {
        match power_catalog::get(self.powers[p as usize].id).after_energy_reset {
            Some(run) => run(self, p, owner, reset_owner),
            None => {
                if !self.defect_after_energy_reset(p, owner) && !self.regent_after_energy_reset(p, owner) {
                    self.unported("after_energy_reset");
                }
            },
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn power_after_power_amount_changed(
        &mut self,
        p: PRef,
        owner: CId,
        target: CId,
        changed_id: PowerId,
        delta: i32,
        applier: Option<CId>,
        source: Option<KRef>,
    ) {
        match power_catalog::get(self.powers[p as usize].id).after_power_amount_changed {
            Some(run) => run(self, p, owner, target, changed_id, delta, applier, source),
            None => {
                if !self.defect_after_power_amount_changed(p, owner, target, changed_id, delta, applier, source) {
                    self.unported("after_power_amount_changed");
                }
            },
        }
    }

    fn power_after_damage_received(
        &mut self,
        p: PRef,
        owner: CId,
        target: CId,
        dealer: Option<CId>,
        damage: i32,
        _total_damage: i32,
        blocked_damage: i32,
        props: Props,
    ) {
        match power_catalog::get(self.powers[p as usize].id).after_damage_received {
            Some(run) => run(self, p, owner, target, dealer, damage, blocked_damage, props),
            None => self.unported("after_damage_received"),
        }
    }

    fn power_after_damage_given(
        &mut self,
        p: PRef,
        owner: CId,
        target: CId,
        dealer: Option<CId>,
        damage: i32,
        total_damage: i32,
        props: Props,
    ) {
        match power_catalog::get(self.powers[p as usize].id).after_damage_given {
            Some(run) => run(self, p, owner, target, dealer, damage, total_damage, props),
            None => {
                self.unported("after_damage_given");
            },
        }
    }

    fn power_after_player_turn_start(&mut self, p: PRef, owner: CId, turn_owner: CId) {
        if owner != turn_owner {
            return;
        }
        match power_catalog::get(self.powers[p as usize].id).after_player_turn_start {
            Some(run) => run(self, p, owner, turn_owner),
            None => {
                if !self.defect_after_player_turn_start(p, owner) {
                    self.unported("after_player_turn_start");
                }
            },
        }
    }

    fn power_before_attack(
        &mut self,
        p: PRef,
        owner: CId,
        attacker: Option<CId>,
        _target: Option<CId>,
        props: Props,
        card: Option<KRef>,
    ) {
        match power_catalog::get(self.powers[p as usize].id).before_attack {
            Some(run) => run(self, p, owner, attacker, props, card),
            None => self.unported("before_attack"),
        }
    }

    fn power_after_attack(
        &mut self,
        p: PRef,
        owner: CId,
        attacker: Option<CId>,
        target: Option<CId>,
        props: Props,
        card: Option<KRef>,
    ) {
        match power_catalog::get(self.powers[p as usize].id).after_attack {
            Some(run) => run(self, p, owner, attacker, target, props, card),
            None => self.unported("after_attack"),
        }
    }

    /// Packet fire-site companion for r7 `AttackContext.results` / `damage_result_groups`.
    /// The Rust damage engine has no redirection result expansion yet, so each recorded
    /// `apply_damage` result is one command result group for the current attack.
    pub(crate) fn power_record_attack_damage_result(
        &mut self,
        dealer: Option<CId>,
        props: Props,
        hit: crate::combat::AttackHit,
    ) {
        let Some(dealer) = dealer else {
            return;
        };
        let (target, unblocked) = (hit.receiver, hit.unblocked);
        // AttackCommand.AddResultsInternal: only the issuing code's own command.
        let scope = self.attack_scope;
        if let Some(attack) = self.attack_stack.iter_mut().rev().find(|a| a.scope == scope) {
            attack.results.push(hit);
        }
        self.suck_record_attack_hit(dealer, target, unblocked, props);
    }

    fn power_after_block_gained(&mut self, p: PRef, owner: CId, creature: CId, amount: i32) {
        match power_catalog::get(self.powers[p as usize].id).after_block_gained {
            Some(run) => run(self, p, owner, creature, amount),
            None => self.unported("after_block_gained"),
        }
    }

    fn power_after_block_cleared(&mut self, p: PRef, owner: CId, creature: CId) {
        match power_catalog::get(self.powers[p as usize].id).after_block_cleared {
            Some(run) => run(self, p, owner, creature),
            None => self.unported("after_block_cleared"),
        }
    }

    fn power_stun_enemy_with_follow_up(&mut self, owner: CId, state_id: &str, body: crate::monster::StunMove) -> bool {
        let follow_up = {
            let Some(ai) = self.cr(owner).ai.as_ref() else {
                return false;
            };
            let Some(index) = ai.def().states.iter().position(|s| s.id == state_id) else {
                return false;
            };
            index as u8
        };
        self.stun_enemy_with_move(owner, body, Some(follow_up))
    }

    #[inline]
    pub(crate) fn consume_ignore_next_instance(&mut self, p: PRef) -> bool {
        let ignored = self.powers[p as usize].ignore_next_instance;
        self.powers[p as usize].ignore_next_instance = false;
        ignored
    }

    pub(crate) fn power_gain_unpowered_block(&mut self, owner: CId, amount: i32) -> i32 {
        let _block = self.orb_trace("gain_block", Some(owner));
        // C# CreatureCmd.GainBlock, including FrostOrb's Hibernate recipients.
        if self.is_over_or_ending() || self.cr(owner).is_dead() {
            return 0;
        }
        let before = self.cr(owner).block;
        self.gain_recorded_block(owner,amount);
        let gained = self.cr(owner).block - before;
        if gained > 0 {
            self.fire(
                Hook::AfterBlockGained,
                Ev::BlockGained {
                    creature: owner,
                    amount: gained,
                },
                None,
            );
        }
        gained
    }

    // ───────────────────────────── value pipelines ─────────────────────────────

    /// CreatureCmd.Damage with neither dealer nor cardSource still calls the
    /// damage hooks. `deal_damage(None, ...)` itself accepts precomputed loss.
    pub(crate) fn deal_sourceless_damage(&mut self, target: CId, base: i32, props: Props) {
        let (damage, fault) = self.query_damage(base, None, Some(target), props, None, None, false, false);
        self.apply_query_fault(fault);
        self.deal_damage(None, target, damage, props);
    }

    /// `hooks.modify_damage` (Hook.ModifyDamageInternal).
    pub fn modify_damage(
        &mut self,
        base: i32,
        dealer: Option<CId>,
        target: CId,
        props: Props,
        card: Option<KRef>,
    ) -> i32 {
        let (amount, fault) = self.query_damage(base, dealer, Some(target), props, card, self.active_card, false, false);
        self.apply_query_fault(fault);
        amount
    }

    /// Hook.ModifyDamage for a CreatureCmd.Damage without a card source, such as an orb hit.
    pub(crate) fn modify_sourceless_damage(&mut self, base: i32, dealer: Option<CId>, target: CId,
        props: Props) -> i32 {
        let (amount, fault) = self.query_damage(base, dealer, Some(target), props, None, None, false, false);
        self.apply_query_fault(fault);
        amount
    }

    /// DamageVar/OstyDamageVar.UpdatePreview: same hooks, explicit card source,
    /// no CardPlay command, no RNG or mutation of active_card/fault.
    pub fn preview_damage(&self, base: i32, dealer: Option<CId>, target: Option<CId>,
        props: Props, card: Option<KRef>) -> Result<i32, &'static str> {
        let (amount, fault) = self.query_damage(base, dealer, target, props, card, card, true, false);
        match fault { Some(reason) => Err(reason), None => Ok(amount) }
    }

    /// Calc's Shiv preview with the live Phantom Blades additive bonus cancelled.
    pub fn preview_damage_without_phantom_blades(&self, base: i32, dealer: Option<CId>, target: Option<CId>,
        props: Props, card: Option<KRef>) -> Result<i32, &'static str> {
        let (amount, fault) = self.query_damage(base, dealer, target, props, card, card, true, true);
        match fault { Some(reason) => Err(reason), None => Ok(amount) }
    }

    /// Original AttackIntent.GetSingleDamage uses the local actor as its target.
    /// Dynamic DamageCalc delegates share their existing gameplay accessors.
    pub fn public_intent(&self, enemy: CId, actor: CId, index: usize) -> Result<Option<IntentDef>, &'static str> {
        let Some(ai) = self.cr(enemy).ai.as_ref() else { return Ok(None); };
        let Some(next) = ai.peek_move() else { return Ok(None); };
        self.forecast_intent(enemy, actor, next, index)
    }

    /// `IntentColumns` for a forecast candidate, with dynamic intent values evaluated now.
    pub fn forecast_intent(&self, enemy: CId, actor: CId, next: u8, index: usize) -> Result<Option<IntentDef>, &'static str> {
        let Some(ai) = self.cr(enemy).ai.as_ref() else { return Ok(None); };
        let Some(mut intent) = ai.intents(next).get(index).copied() else { return Ok(None); };
        crate::dread::adjust_intent(&mut intent, ai.kind, ai.state_id(next), self.run.game_mode == crate::dread::GameMode::Dread);
        if matches!(intent.kind, IntentType::Attack | IntentType::MultiAttack | IntentType::DeathBlow) {
            intent.damage = match ai.kind {
                MonsterKind::TheForgotten if next == crate::identity::NATIVE_FORGOTTEN_DREAD[usize::from(ai.band)] => self.forgotten_dread_damage(enemy),
                MonsterKind::WaterfallGiant if next == crate::identity::NATIVE_WATERFALL_PRESSURE[usize::from(ai.band)] => self.waterfall_pressure_gun_damage(enemy),
                MonsterKind::WaterfallGiant if next == crate::identity::NATIVE_WATERFALL_ERUPTION[usize::from(ai.band)] => self.waterfall_eruption_damage(enemy),
                _ => intent.damage,
            };
            if ai.kind == MonsterKind::TestSubject && next == crate::identity::NATIVE_TEST_SUBJECT_CLAW[usize::from(ai.band)] {
                intent.hits = self.test_subject_claw_hits(enemy);
            }
            intent.damage = self.preview_damage(intent.damage, Some(enemy), Some(actor), Props::MOVE, None)?;
        }
        Ok(Some(intent))
    }

    fn query_damage(&self, base: i32, dealer: Option<CId>, target: Option<CId>, props: Props,
        card: Option<KRef>, source_card: Option<KRef>, preview: bool, skip_phantom_blades: bool) -> (i32, Option<&'static str>) {
        let mut fault = None;
        // CreatureCmd.Damage continues its already-issued target batch when
        // Thorns kills the attacker. AttackCommand gates NEW hits separately.
        let mut damage = base as f64;
        if let Some(k) = card {
            // fire: core/hooks.py:202
            // Hook.ModifyDamage: both enchantment modifiers precede global
            // additive powers (Strength) and global multipliers (Vulnerable).
            damage = self.enchanted_damage(base, props, k);
        }
        for c in self.all_creatures() {
            for p in self.listeners_of(c, Hook::ModifyDamageAdditive) {
                if skip_phantom_blades && self.powers[p as usize].id == PowerId::PhantomBlades { continue; }
                damage += self.power_damage_additive(p, c, dealer, target, props, source_card, preview, &mut fault) as f64;
            }
        }
        // relic fire: core/hooks.py:162
        for r in 0..self.run.relics.len() {
            damage += self.query_relic_damage_additive(r, self.run.relics[r].owner, dealer, target.unwrap_or(PLAYER), props, card, &mut fault) as f64;
        }
        for c in self.all_creatures() {
            for p in self.listeners_of(c, Hook::ModifyDamageMultiplicative) {
                damage = self.apply_power_damage_multiplier(damage, p, c, dealer, target, props, source_card, &mut fault);
            }
        }
        // relic fire: core/hooks.py:162
        for r in 0..self.run.relics.len() {
            damage *= self.query_relic_damage_multiplicative(r, self.run.relics[r].owner, dealer, target, props, card, &mut fault);
        }
        // Card listeners after relics (CombatState.IterateHookListeners): WahHammer's own
        // ModifyDamageMultiplicative when it is the card source.
        if let Some(k) = source_card {
            damage *= crate::content::cards_fool::damage_multiplier(self, k, target);
        }
        let mut cap = f64::INFINITY;
        for c in self.all_creatures() {
            for p in self.listeners_of(c, Hook::ModifyDamageCap) {
                cap = cap.min(self.power_damage_cap(p, c, dealer, target, props, &mut fault));
            }
        }
        if damage > cap {
            damage = cap;
        }
        ((damage.floor() as i32).max(0), fault)
    }

    /// ModifyDamageHookType.Cap: keep damage caps without additive/multiplicative hooks.
    pub(crate) fn cap_damage(&mut self, amount: i32, dealer: Option<CId>, target: CId, props: Props) -> i32 {
        let mut fault = None;
        let mut cap = f64::INFINITY;
        for c in self.all_creatures() {
            for p in self.listeners_of(c, Hook::ModifyDamageCap) {
                cap = cap.min(self.power_damage_cap(p, c, dealer, Some(target), props, &mut fault));
            }
        }
        if let Some(reason) = fault { self.unported(reason); }
        ((amount as f64).min(cap).floor() as i32).max(0)
    }

    /// `cards/ironclad.py:_calculate_untargeted_card_damage` / r7 `modify_damage`
    /// with `target=None`. Target-side listeners are neutral, while dealer/card/relic
    /// modifiers still see the exhausted card as the active source.
    pub(crate) fn modify_untargeted_card_damage(
        &mut self,
        base: i32,
        dealer: CId,
        card: KRef,
    ) -> i32 {
        use power_catalog::Untargeted;
        if self.cr(dealer).is_dead() && !self.cr(dealer).is_player {
            return 0;
        }
        // Preserve the gameplay path's explicit null-target listener contract.
        // C# Thrash.OnPlay passes cardSource without a CardPlay command.
        let previous_card = self.active_card.replace(card);
        let props = Props::MOVE;
        let mut damage = base as f64;
        damage += crate::card::enchant::damage_additive(&self.cards[card as usize], props) as f64;
        damage *= crate::card::enchant::damage_multiplicative(&self.cards[card as usize], props);

        for c in self.all_creatures() {
            for p in self.listeners_of(c, Hook::ModifyDamageAdditive) {
                match power_catalog::get(self.powers[p as usize].id).untargeted_add {
                    Some(run) => damage += run(self, p, c, dealer, card) as f64,
                    None if fool_dispatch::is_fool_power(self.powers[p as usize].id) => {
                        damage += self.fool_damage_additive(p, Some(dealer), props, Some(card)).unwrap_or(0) as f64;
                    }
                    _ => self.unported("untargeted damage additive"),
                }
            }
        }
        for r in 0..self.run.relics.len() {
            damage += self.relic_damage_additive(r, self.run.relics[r].owner, Some(dealer), PLAYER, props, Some(card)) as f64;
        }
        for c in self.all_creatures() {
            for p in self.listeners_of(c, Hook::ModifyDamageMultiplicative) {
                match power_catalog::get(self.powers[p as usize].id).untargeted_mul {
                    Untargeted::Query => {
                        let mut fault = None;
                        damage = self.apply_power_damage_multiplier(damage, p, c, Some(dealer), None, props,
                            Some(card), &mut fault);
                        if let Some(reason) = fault { self.unported(reason); }
                    }
                    Untargeted::Neutral => {}
                    _ if fool_dispatch::is_fool_power(self.powers[p as usize].id) => {
                        damage *= self.fool_damage_multiplicative(p, None, Some(dealer), props, Some(card)).unwrap_or(1.0);
                    }
                    _ => self.unported("untargeted damage multiplicative"),
                }
            }
        }
        for r in 0..self.run.relics.len() {
            damage *= self.relic_damage_multiplicative(r, self.run.relics[r].owner, Some(dealer), None, props, Some(card));
        }
        // All currently ported caps are target-side and therefore neutral for target=None.
        for c in self.all_creatures() {
            for p in self.listeners_of(c, Hook::ModifyDamageCap) {
                if !power_catalog::get(self.powers[p as usize].id).neutral_untargeted_cap {
                    self.unported("untargeted damage cap");
                }
            }
        }
        self.active_card = previous_card;
        (damage.floor() as i32).max(0)
    }

    fn power_damage_additive(
        &self,
        p: PRef,
        owner: CId,
        dealer: Option<CId>,
        target: Option<CId>,
        props: Props,
        source_card: Option<KRef>,
        preview: bool,
        fault: &mut Option<&'static str>,
    ) -> i32 {
        match power_catalog::get(self.powers[p as usize].id).damage_additive {
            Some(run) => run(self, p, owner, dealer, target, props, source_card, preview, fault),
            None => {
                if let Some(v) = self.fool_damage_additive(p, dealer, props, source_card) {
                    return v;
                }
                fault.get_or_insert("damage additive");
                0
            },
        }
    }

    fn apply_power_damage_multiplier(&self, damage: f64, p: PRef, owner: CId,
        dealer: Option<CId>, target: Option<CId>, props: Props, card: Option<KRef>,
        fault: &mut Option<&'static str>) -> f64 {
        if self.powers[p as usize].id == PowerId::Shrink {
            // Apply the decimal percentage before division, so 90 * 7 / 10 stays 63.
            return if dealer == Some(owner) && props.is_powered_attack() { damage * 7.0 / 10.0 } else { damage };
        }
        damage * self.power_damage_multiplicative(p, owner, dealer, target, props, card, fault)
    }

    fn power_damage_multiplicative(
        &self,
        p: PRef,
        owner: CId,
        dealer: Option<CId>,
        target: Option<CId>,
        props: Props,
        source_card: Option<KRef>,
        fault: &mut Option<&'static str>,
    ) -> f64 {
        let hooks = power_catalog::get(self.powers[p as usize].id);
        match hooks.damage_multiplicative {
            Some(run) => run(self, p, owner, dealer, target, props, source_card, fault),
            None => {
                if target.is_none() && hooks.untargeted_mul == power_catalog::Untargeted::Neutral { return 1.0; }
                if let Some(v) = self.fool_damage_multiplicative(p, target, dealer, props, source_card) {
                    return v;
                }
                fault.get_or_insert("damage multiplicative");
                1.0
            },
        }
    }

    fn power_damage_cap(
        &self,
        p: PRef,
        owner: CId,
        dealer: Option<CId>,
        target: Option<CId>,
        _props: Props,
        fault: &mut Option<&'static str>,
    ) -> f64 {
        match power_catalog::get(self.powers[p as usize].id).damage_cap {
            Some(run) => run(self, p, owner, dealer, target, fault),
            None => {
                fault.get_or_insert("damage cap");
                f64::INFINITY
            },
        }
    }

    /// `hooks.modify_block` (Hook.ModifyBlock).
    pub fn modify_block(
        &mut self,
        base: i32,
        target: CId,
        props: Props,
        card: Option<KRef>,
    ) -> i32 {
        // A real gain from a card inside its own play carries that CardPlay
        // (CreatureCmd.GainBlock(.., cardPlay)); any other gain carries none.
        let play = card.map_or(0, |k| self.fool_play_id(k));
        let (result, modified, modified_relics, fault) = self.query_block(base, target, props, card, play);
        self.apply_query_fault(fault);
        self.fool_mark_block_bonus(props, card, play);
        if modified {
            for c in self.all_creatures() {
                for p in self.listeners_of(c, Hook::AfterModifyingBlockAmount) {
                    match power_catalog::get(self.powers[p as usize].id).after_modifying_block {
                        Some(run) => run(self, p, c),
                        None => self.unported("after_modifying_block_amount"),
                    }
                }
            }
            for r in modified_relics { self.relic_after_modifying_block(r, self.run.relics[r].owner, result, card); }
        }
        result
    }

    /// BlockVar.UpdatePreview does not execute AfterModifyingBlock callbacks and passes
    /// cardPlay = null, even while the source card's own play is suspended.
    pub fn preview_block(&self, base: i32, target: CId, props: Props, card: Option<KRef>) -> Result<i32, &'static str> {
        let (amount, _, _, fault) = self.query_block(base, target, props, card, 0);
        match fault { Some(reason) => Err(reason), None => Ok(amount) }
    }

    pub(crate) fn enchanted_damage(&self, base: i32, props: Props, k: KRef) -> f64 {
        let card = &self.cards[k as usize];
        (base as f64 + crate::card::enchant::damage_additive(card, props) as f64)
            * crate::card::enchant::damage_multiplicative(card, props)
    }

    pub(crate) fn enchanted_block(&self, base: i32, props: Props, k: KRef) -> f64 {
        base as f64 + crate::card::enchant::block_additive(&self.cards[k as usize], props) as f64
    }

    /// Hook.ModifyBlock; `play` is the C# CardPlay identity (0 = null).
    fn query_block(&self, base: i32, target: CId, props: Props, card: Option<KRef>, play: i32)
        -> (i32, bool, ArrayVec<usize, 32>, Option<&'static str>) {
        let mut fault = None;
        let mut block = base as f64;
        if let Some(k) = card {
            // fire: core/hooks.py:405
            block = self.enchanted_block(base, props, k);
        }
        let mut modified = false;
        for c in self.all_creatures() {
            for p in self.listeners_of(c, Hook::ModifyBlockAdditive) {
                let d = self.power_block_additive(p, c, target, props, card, play, &mut fault);
                block += d as f64;
                modified |= d != 0;
            }
        }
        // relic fire: core/hooks.py:386
        for r in 0..self.run.relics.len() {
            let d = self.relic_block_additive(r, self.run.relics[r].owner, target, props, card);
            block += d as f64;
            modified |= d != 0;
        }
        let mut modified_relics = ArrayVec::<usize, 32>::new();
        for c in self.all_creatures() {
            for p in self.listeners_of(c, Hook::ModifyBlockMultiplicative) {
                let m = self.power_block_multiplicative(p, c, target, props, card, &mut fault);
                block *= m;
                modified |= m != 1.0;
            }
        }
        // relic fire: core/hooks.py:386
        for r in 0..self.run.relics.len() {
            let m = self.query_relic_block_multiplicative(r, self.run.relics[r].owner, target, props, card, &mut fault);
            block *= m;
            if m != 1.0 {
                modified = true;
                if modified_relics.len() < modified_relics.capacity() {
                    modified_relics.push(r);
                } else {
                    fault.get_or_insert("too many relic block modifiers");
                }
            }
        }
        // MultiplayerScalingModel.ModifyBlockMultiplicative (identity with one player).
        let (scaled, scaling_fault) = self.scale_monster_block_readonly(block, target, props);
        block = scaled; if let Some(reason) = scaling_fault { fault.get_or_insert(reason); }
        let result = (block.floor() as i32).max(0);
        (result, modified, modified_relics, fault)
    }

    fn power_block_additive(
        &self,
        p: PRef,
        owner: CId,
        target: CId,
        props: Props,
        card: Option<KRef>,
        play: i32,
        fault: &mut Option<&'static str>,
    ) -> i32 {
        match power_catalog::get(self.powers[p as usize].id).block_additive {
            Some(run) => run(self, p, owner, target, props, card, play, fault),
            None => {
                fault.get_or_insert("block additive");
                0
            },
        }
    }

    fn power_block_multiplicative(
        &self,
        p: PRef,
        owner: CId,
        target: CId,
        props: Props,
        card: Option<KRef>,
        fault: &mut Option<&'static str>,
    ) -> f64 {
        match power_catalog::get(self.powers[p as usize].id).block_multiplicative {
            Some(run) => run(self, p, owner, target, props, card, fault),
            None => {
                    fault.get_or_insert("block multiplicative");
                1.0
            },
        }
    }

    fn power_after_combat_end(&mut self, p: PRef, owner: CId) {
        match power_catalog::get(self.powers[p as usize].id).after_combat_end {
            Some(run) => run(self, p, owner),
            None => self.unported("after_combat_end"),
        }
    }

    /// C# Hook.ModifyHpLost: BeforeOsty runs on the original target; AfterOsty
    /// runs on the redirected receiver and again on the original target's overkill.
    /// Powers that changed the amount are added to `modifiers`, the listeners
    /// ApplyDamageResults later calls AfterModifyingHpLost... on.
    pub(crate) fn modify_hp_lost_phase(
        &mut self, amount: i32, target: CId, dealer: Option<CId>, _props: Props, before: bool,
        card_source: Option<KRef>, modifiers: &mut Vec<PRef>,
    ) -> i32 {
        let mut result = amount.max(0);
        for hook in [
            Hook::ModifyHpLostBeforeOstyLate,
            Hook::ModifyHpLost,
            Hook::ModifyHpLostLate,
        ] {
            if (hook == Hook::ModifyHpLostBeforeOstyLate) != before {
                continue;
            }
            for c in self.all_creatures() {
                for p in self.listeners_of(c, hook) {
                    if let Some(run) = power_catalog::get(self.powers[p as usize].id).hp_lost {
                        let before_modifier = result;
                        result = run(self, p, c, target, hook, result, card_source);
                        if result != before_modifier { modifiers.push(p); }
                    } else {
                        self.unported("modify_hp_lost");
                    }
                }
            }
            if hook == Hook::ModifyHpLost {
                // relic fire: core/hooks.py modify_hp_lost_after_osty (between the power stages)
                for r in 0..self.run.relics.len() {
                    result = self.relic_modify_hp_lost(r, self.run.relics[r].owner, result, target, dealer, _props);
                }
            }
            if hook == Hook::ModifyHpLostLate {
                for r in 0..self.run.relics.len() {
                    result = self.relic_modify_hp_lost_after_osty_late(r, result, target, dealer, _props);
                }
            }
        }
        result.max(0)
    }

    /// Hook.AfterModifyingHpLostAfterOsty inside ApplyDamageResults. BufferPower is its only
    /// listener with an effect (PowerCmd.Decrement); the others only Flash.
    pub(crate) fn after_modifying_hp_lost_after_osty(&mut self, modifiers: &[PRef]) {
        for &p in modifiers {
            if self.powers[p as usize].id != PowerId::Buffer { continue; }
            let owner = self.powers[p as usize].owner;
            if !self.cr(owner).power_list().contains(&p) { continue; }
            self.set_recorded_power_amount(p, self.powers[p as usize].amount - 1);
            if self.powers[p as usize].amount <= 0 && self.cr(owner).power_list().contains(&p) {
                self.remove_power(owner, p);
            }
        }
    }

    pub fn modify_hand_draw(&mut self, base: i32, owner: CId) -> i32 {
        let mut draw = base;
        let mut remove_after: SmallVec<[PRef; 2]> = SmallVec::new();
        // powers (r7 hooks.modify_hand_draw), then relics; late stage the same.
        for p in self.listeners_of(owner, Hook::ModifyHandDraw) {
            if let Some(run) = power_catalog::get(self.powers[p as usize].id).hand_draw {
                let (next, remove) = run(self, p, draw);
                if remove { remove_after.push(p); }
                draw = next;
            } else if let Some(next) = self.chars_modify_hand_draw(p, draw)
                .or_else(|| self.defect_modify_hand_draw(p, draw))
                .or_else(|| self.fool_modify_hand_draw(p, owner, draw))
            {
                draw = next;
            } else {
                self.unported("modify_hand_draw");
            }
        }
        let mut changed = ArrayVec::<usize, 32>::new();
        // relic fire: core/hooks.py:522
        for r in 0..self.run.relics.len() {
            let before = draw;
            draw = self.relic_modify_hand_draw(r, owner, draw, false);
            if draw != before && !changed.contains(&r) {
                if changed.len() < changed.capacity() { changed.push(r); } else { self.unported("too many draw modifiers"); }
            }
        }
        if !self.listeners_of(owner, Hook::ModifyHandDrawLate).is_empty() {
            self.unported("modify_hand_draw");
        }
        // relic fire: core/hooks.py:522
        for r in 0..self.run.relics.len() {
            let before = draw;
            draw = self.relic_modify_hand_draw(r, owner, draw, true);
            if draw != before && !changed.contains(&r) {
                if changed.len() < changed.capacity() { changed.push(r); } else { self.unported("too many draw modifiers"); }
            }
        }
        for p in remove_after {
            if self.cr(owner).power_list().contains(&p) { self.remove_power(owner, p); }
        }
        // relic fire: core/hooks.py:522
        for r in changed { self.relic_after_modifying_hand_draw(r, owner); }
        draw.max(0)
    }

    /// `Hook.ModifyMaxEnergy` over `owner`'s base max energy.
    pub fn max_energy(&mut self, owner: CId) -> i32 {
        let mut energy = self.players[owner].base_max_energy;
        for p in self.listeners_of(owner, Hook::ModifyMaxEnergy) {
            energy = match power_catalog::get(self.powers[p as usize].id).max_energy {
                Some(run) => run(self, p, energy),
                None => {
                    self.unported("modify_max_energy");
                    energy
                },
            };
        }
        // relic fire: core/hooks.py:565 (after power modifiers)
        for r in 0..self.run.relics.len() {
            energy = self.relic_modify_max_energy(r, owner, energy);
        }
        energy.max(0)
    }

    /// One pass of C# `Hook.ModifyEnergyCostInCombat` over the owner's powers:
    /// `late == false` is `TryModifyEnergyCostInCombat` (Curious, Tangled), `late == true` is
    /// `TryModifyEnergyCostInCombatLate` (Corruption, FreeAttack/Skill/Power). Relics follow
    /// each pass (`relic_modify_card_cost`).
    pub fn modify_card_cost(&self, owner: CId, k: KRef, mut cost: i32, late: bool) -> i32 {
        for &p in &self.cr(owner).powers {
            let modified = power_catalog::get(self.powers[p as usize].id).card_cost
                .and_then(|run| run(self, p, owner, k, cost, late));
            if let Some(modified) = modified {
                // CardEnergyCost.GetWithModifiers clamps once after the whole global
                // pipeline. Curious's own clamp above is part of that power's C# method.
                cost = modified;
            }
        }
        cost
    }

    #[allow(clippy::too_many_arguments)]
    fn power_modify_card_play_result(
        &mut self,
        p: PRef,
        owner: CId,
        k: KRef,
        _is_auto_play: bool,
        energy_value: i32,
        pile: PileKind,
        pos: PilePos,
    ) -> (PileKind, PilePos) {
        match power_catalog::get(self.powers[p as usize].id).modify_card_play_result {
            Some(run) => run(self, p, owner, k, energy_value, pile, pos),
            None => {
                self.unported("modify_card_play_result_pile_type_and_position");
                (pile, pos)
            },
        }
    }

    fn power_after_modifying_card_play_result(
        &mut self,
        p: PRef,
        owner: CId,
        _k: KRef,
        _pile: PileKind,
        _pos: PilePos,
    ) {
        match power_catalog::get(self.powers[p as usize].id).after_modifying_card_play_result {
            Some(run) => run(self, p, owner),
            None => self.unported("after_modifying_card_play_result_pile_or_position"),
        }
    }

    pub fn modify_card_play_result(
        &mut self,
        k: KRef,
        is_auto_play: bool,
        energy_value: i32,
        mut pile: PileKind,
        mut pos: PilePos,
    ) -> (PileKind, PilePos) {
        let mut modifiers: ArrayVec<(PRef, CId), 32> = ArrayVec::new();
        for owner in self.all_creatures() {
            for p in self.listeners_of(owner, Hook::ModifyCardPlayResultPileTypeAndPosition) {
                let previous = (pile, pos);
                (pile, pos) = self.power_modify_card_play_result(
                    p,
                    owner,
                    k,
                    is_auto_play,
                    energy_value,
                    pile,
                    pos,
                );
                if (pile, pos) != previous {
                    modifiers.push((p, owner));
                }
            }
        }
        for (p, owner) in modifiers {
            if self.powers[p as usize]
                .meta()
                .listens(Hook::AfterModifyingCardPlayResultPileOrPosition)
            {
                self.power_after_modifying_card_play_result(p, owner, k, pile, pos);
            }
        }
        (pile, pos)
    }

    fn power_modify_card_play_count(&mut self, p: PRef, owner: CId, k: KRef, count: i32) -> i32 {
        match power_catalog::get(self.powers[p as usize].id).modify_card_play_count {
            Some(run) => run(self, p, owner, k, count),
            None => {
                if let Some(v) = self.defect_modify_card_play_count(p, owner, k, count)
                    .or_else(|| self.fool_modify_play_count(p, k, count))
                {
                    return v;
                }
                self.unported("modify_card_play_count");
                count
            },
        }
    }

    fn power_after_modifying_card_play_count(&mut self, p: PRef, owner: CId, k: KRef) {
        match power_catalog::get(self.powers[p as usize].id).after_modifying_card_play_count {
            Some(run) => run(self, p, owner, k),
            None => {
                if !self.defect_after_modifying_card_play_count(p, owner, k)
                    && !self.fool_after_modifying_play_count(p)
                {
                    self.unported("after_modifying_card_play_count");
                }
            },
        }
    }

    pub fn modify_card_play_count(
        &mut self,
        base: i32,
        k: KRef,
    ) -> (i32, SmallVec<[(PRef, CId); 32]>) {
        let mut count = base;
        let mut modifiers = SmallVec::new();
        for c in self.all_creatures() {
            for p in self.listeners_of(c, Hook::ModifyCardPlayCount) {
                let before = count;
                count = self.power_modify_card_play_count(p, c, k, count);
                if count != before {
                    modifiers.push((p, c));
                }
            }
        }
        (count, modifiers)
    }

    /// Relic part of `hooks.modify_card_play_count` (runs after the power listeners); returns
    /// the relics that changed the count, for the after-modifying hook.
    pub fn relic_modify_card_play_count_all(&mut self, base: i32, k: KRef) -> (i32, ArrayVec<usize, 32>) {
        let mut count = base;
        let mut changed = ArrayVec::new();
        // relic fire: core/hooks.py:590
        for r in 0..self.run.relics.len() {
            let before = count;
            count = self.relic_modify_card_play_count(r, self.run.relics[r].owner, k, count);
            if count != before && !changed.is_full() {
                changed.push(r);
            }
        }
        (count, changed)
    }

    pub fn fire_after_modifying_card_play_count(
        &mut self,
        k: KRef,
        modifiers: SmallVec<[(PRef, CId); 32]>,
    ) {
        for (p, owner) in modifiers {
            if self.cr(owner).power_list().contains(&p)
                && self.powers[p as usize]
                    .meta()
                    .listens(Hook::AfterModifyingCardPlayCount)
            {
                self.power_after_modifying_card_play_count(p, owner, k);
            }
        }
    }

    pub fn should_draw(&mut self, owner: CId, from_hand_draw: bool) -> bool {
        for p in self.listeners_of(owner, Hook::ShouldDraw) {
            let allowed = match power_catalog::get(self.powers[p as usize].id).should_draw {
                Some(run) => run(from_hand_draw),
                None => { self.unported("should_draw"); true }
            };
            if !allowed { return false; }
        }
        // relic fire: core/hooks.py:762
        for r in 0..self.run.relics.len() {
            if self.relic_should_draw(r, owner, from_hand_draw) == Some(false) {
                return false;
            }
        }
        true
    }

    /// Body of the injected stun move (`MonsterAi::stun_move`).
    pub(crate) fn power_on_stunned_move(&mut self, owner: CId) {
        let Some(ai) = self.cr_mut(owner).ai.as_mut() else { return };
        match std::mem::take(&mut ai.stun_move) {
            crate::monster::StunMove::Nothing => {}
            crate::monster::StunMove::BeetleWakeUp => {
                if let Some(plating) = self.find_power(owner, PowerId::Plating) {
                    self.remove_power(owner, plating);
                }
            }
            crate::monster::StunMove::BowlbugRockDizzy => self.bowlbug_rock_regain_balance(owner),
        }
    }

    pub fn should_flush(&mut self, owner: CId) -> bool {
        for c in self.all_creatures() {
            for p in self.listeners_of(c, Hook::ShouldFlush) {
                let allowed = match power_catalog::get(self.powers[p as usize].id).should_flush {
                    Some(run) => run(c, owner),
                    None => { self.unported("should_flush"); true }
                };
                if !allowed { return false; }
            }
        }
        // relic fire: core/hooks.py should_flush (relics after powers)
        for r in 0..self.run.relics.len() {
            if self.relic_should_flush(r, owner) == Some(false) {
                return false;
            }
        }
        true
    }

    /// Optional power playability methods used by r7 `hooks.should_play`.
    pub fn powers_allow_card_play(&self, k: KRef) -> bool {
        if !self.fool_should_play(k) { return false; }
        let owner = self.cards[k as usize].owner;
        [PowerId::ChainsOfBinding, PowerId::Ringing, PowerId::Sloth, PowerId::Smoggy].into_iter().all(|id| {
            self.find_power(owner, id).is_none_or(|p| (power_catalog::get(id).allows_play)(self, p, owner, k))
        })
    }

    /// `block_clear_preventer`.
    pub fn clear_block(&mut self, c: CId) {
        let mut should_clear = true;
        for o in self.all_creatures() {
            for p in self.listeners_of(o, Hook::ShouldClearBlock) {
                match power_catalog::get(self.powers[p as usize].id).clear_block
                    .map(|run| run(o, c)).or_else(|| self.chars_should_clear_block(p, o, c)) {
                    Some(false) => should_clear = false,
                    Some(true) => {}
                    None => self.unported("should_clear_block"),
                }
            }
        }
        // Powers first (Barricade); a power preventer skips the relic pass.
        if !should_clear {
            return;
        }
        let mut preventer = None;
        // relic fire: core/hooks.py:650
        for r in 0..self.run.relics.len() {
            if self.relic_should_clear_block(r, self.run.relics[r].owner, c) == Some(false) {
                preventer = Some(r);
                break;
            }
        }
        if let Some(r) = preventer {
            // relic fire: core/hooks.py:665
            self.relic_after_preventing_block_clear(r, self.run.relics[r].owner, c);
        } else {
            let before=crate::between::PublicState::of(self.cr(c));
            self.cr_mut(c).block = 0;
            self.record_block_change(c,"clear",before);
        }
    }

    /// `Hook.ShouldPlayerResetEnergy(owner)` filters each relic's Owner.
    pub fn should_reset_energy(&mut self, owner: CId) -> bool {
        // relic fire: core/hooks.py:674
        for r in 0..self.run.relics.len() {
            if self.relic_should_reset_energy(r, owner) == Some(false) {
                return false;
            }
        }
        true
    }

    // ─────────────────── power-amount hooks around Creature.apply_power ───────────────────

    pub fn fire_before_power_amount_changed(
        &mut self,
        target: CId,
        id: PowerId,
        amount: i32,
        applier: Option<CId>,
        source: Option<KRef>,
        instance: PRef,
    ) {
        self.fire(
            Hook::BeforePowerAmountChanged,
            Ev::PowerAmount {
                target,
                id,
                amount,
                applier,
                source,
                instance: Some(instance),
            },
            None,
        );
    }

    pub fn modify_power_amount_given(
        &mut self,
        id: PowerId,
        amount: i32,
        giver: Option<CId>,
        target: CId,
        source: Option<KRef>,
    ) -> i32 {
        let mut result = amount;
        // C# applies additive given modifiers before any given multipliers.
        for r in 0..self.run.relics.len() {
            result += self.relic_power_given_additive(r, giver, id);
        }
        // relic fire: core/hooks.py:205
        for r in 0..self.run.relics.len() {
            result = self.relic_modify_power_amount_given(r, self.run.relics[r].owner, id, result, target, source);
        }
        result
    }

    pub fn modify_power_amount_received(&mut self, _id: PowerId, amount: i32, _target: CId, _applier: Option<CId>) -> i32 {
        let mut result = amount;
        // relic fire: core/hooks.py:227
        for r in 0..self.run.relics.len() {
            result = self.relic_modify_power_amount_received(r, self.run.relics[r].owner, _id, result, _target);
        }
        result
    }

    /// `CombatState.after_power_amount_changed`.
    pub fn after_power_amount_changed(
        &mut self,
        target: CId,
        id: PowerId,
        amount: i32,
        applier: Option<CId>,
        source: Option<KRef>,
    ) {
        // DebufferModel.AfterPowerAmountChanged counts changes, not stack
        // amounts. Negative buffs count as debuffs, temporary powers do not,
        // and a player applying a debuff to themselves is excluded.
        if let Some(owner) = applier
            && self.players.is_player(owner) && owner != target
            && Self::power_type_for_amount(id, amount) == PowerType::Debuff
            && !power_meta(id).temporary {
            self.player_debuffs_applied[owner as usize] += 1;
        }
        self.fire(
            Hook::AfterPowerAmountChanged,
            Ev::PowerAmount {
                target,
                id,
                amount,
                applier,
                source,
                instance: None,
            },
            None,
        );
    }

    pub fn power_on_removed(&mut self, p: PRef, owner: CId) {
        if let Some(run) = power_catalog::get(self.powers[p as usize].id).on_removed {
            run(self, p, owner);
        }
    }

    // ───────────────────────────── turn ticks ─────────────────────────────

    /// `fire_after_turn_end`, including the legacy `on_turn_end_enemy_side` tick and removal.
    pub fn fire_after_turn_end(&mut self, side: Side) {
        for c in self.all_creatures() {
            let list = self.cr(c).power_list();
            for p in list {
                let meta = self.powers[p as usize].meta();
                let used_turn_hook = meta.listens(Hook::AfterTurnEnd)
                    || power_catalog::get(self.powers[p as usize].id).force_turn_end;
                let mut used_legacy = false;
                if used_turn_hook {
                    self.power_event(p, c, Hook::AfterTurnEnd, Ev::Side(side));
                }
                if side == Side::Enemy && !used_turn_hook && meta.listens(Hook::OnTurnEndEnemySide)
                {
                    self.power_tick_enemy_side(p);
                    used_legacy = true;
                }
                if (used_turn_hook || used_legacy)
                    && self.powers[p as usize].should_remove()
                    && self.cr(c).powers.contains(&p)
                {
                    self.remove_power(c, p);
                }
            }
        }
        self.fire_relics(Hook::AfterTurnEnd, Ev::Side(side));
        self.fire(Hook::AfterTurnEndLate, Ev::Side(side), None);
    }

    /// `on_turn_end_enemy_side`.
    fn power_tick_enemy_side(&mut self, p: PRef) {
        let before=self.powers[p as usize].amount;
        match power_catalog::get(self.powers[p as usize].id).tick_enemy_side {
            Some(run) => run(self, p),
            None => self.unported("on_turn_end_enemy_side"),
        }
        if before!=self.powers[p as usize].amount {
            self.record_public_power(p,"change",Some(before),true,false);
        }
    }

    /// `fire_after_side_turn_start`, including the legacy `on_turn_start_own_side` tick.
    pub fn fire_after_side_turn_start(&mut self, side: Side) {
        for c in self.all_creatures() {
            for p in self.cr(c).power_list() {
                let meta = self.powers[p as usize].meta();
                let used_turn_hook = meta.listens(Hook::AfterSideTurnStart);
                let mut used_legacy = false;
                if used_turn_hook {
                    self.power_event(p, c, Hook::AfterSideTurnStart, Ev::Side(side));
                } else if self.cr(c).side == side && meta.listens(Hook::OnTurnStartOwnSide) {
                    self.unported("on_turn_start_own_side");
                    used_legacy = true;
                }
                if (used_turn_hook || used_legacy)
                    && self.powers[p as usize].should_remove()
                    && self.cr(c).powers.contains(&p)
                {
                    self.remove_power(c, p);
                }
            }
        }
        self.fire_relics(Hook::AfterSideTurnStart, Ev::Side(side));
    }

    /// `fire_before_turn_end`: very-early, early and normal tiers.
    pub fn fire_before_turn_end(&mut self, side: Side) {
        if side == Side::Player {
            self.pending_turn_end_hooks = Some(TurnEndWalk {
                auto_post_owner: 0, tier: 0, loaded: false, listeners: Vec::new(), next: 0,
                stampede: None, detached: false, resume_stage: crate::combat::TurnStage::PlayerTurnEnd,
            });
            self.resume_turn_end_hooks();
            return;
        }
        for hook in [
            Hook::BeforeTurnEndVeryEarly,
            Hook::BeforeTurnEndEarly,
            Hook::BeforeTurnEnd,
        ] {
            self.fire(hook, Ev::Side(side), None);
            if self.fault.is_some() { return; }
        }
    }

    /// Hook.cs:699-711 snapshots IterateCombatHookListeners and awaits each callback.
    /// Preserve that cursor AND the current Stampede callback's loop across choices.
    /// PendingPlay finishes the child's hooks/result pile before this walk resumes.
    pub(crate) fn resume_turn_end_hooks(&mut self) {
        // CombatManager.cs:1201-1215 waits for AutoPostPlay completion before
        // BeforeSideTurnEnd, and :1411 runs AfterSideTurnEnd only after hand flush.
        // Tier zero adapts Stampede's C# AutoPostPlay hook from the legacy hook enum.
        const HOOKS: &[Hook] = &[Hook::BeforeTurnEnd, Hook::BeforeTurnEndVeryEarly, Hook::BeforeTurnEndEarly, Hook::BeforeTurnEnd];
        if self.pending_turn_end_hooks.is_none() {
            if self.has_parked_turn_end_tasks() {
                self.restore_first_live_choice();
                return;
            }
            self.pending_turn_end_hooks = self.turn_end_join.take();
        }
        while let Some(mut walk) = self.pending_turn_end_hooks.take() {
            if self.fault.is_some() { return; }
            if self.pending_choice.is_some() {
                if self.run.choice_scheduling.is_live() {
                    // CombatManager.cs:1191-1210 starts each seat up to its first
                    // pause. Hook.cs:955-976 does the same for EACH tier callback,
                    // and joins all three tiers only after assigning every task.
                    self.pending_turn_setup = Some(walk.resume_stage);
                    if walk.detached {
                        self.pending_turn_end_hooks = Some(walk);
                        return;
                    }
                    let mut task = walk.clone();
                    task.detached = true;
                    if walk.tier > 0 { task.next = task.listeners.len(); }
                    self.pending_turn_end_hooks = Some(task);
                    self.park_live_choice();
                    walk.stampede = None;
                    if walk.tier == 0 {
                        walk.next = walk.listeners.len();
                    }
                    self.pending_turn_end_hooks = Some(walk);
                    continue;
                }
                // The synchronous test-selector recordings finish this callback
                // before assigning the next one. Only Live parks independent
                // tasks (CombatManager.cs:1191-1210, Hook.cs:955-976).
                self.pending_turn_setup = Some(walk.resume_stage);
                self.pending_turn_end_hooks = Some(walk);
                return;
            }
            if let Some((p, owner, next_iteration)) = walk.stampede.take() {
                self.pending_turn_end_hooks = Some(walk);
                self.stampede_autoplays(p, owner, next_iteration);
                continue;
            }
            // SimpletonPower's awaited AutoPlay loop resumes before the next listener.
            if walk.tier == 0 && self.players[walk.auto_post_owner].fool.simpleton_pending.iter()
                .any(|w| w.depth == self.pending_play.len())
            {
                let owner = walk.auto_post_owner;
                self.pending_turn_end_hooks = Some(walk);
                crate::fool::powers::resume_auto_post_play(self, owner);
                continue;
            }
            if walk.detached && (walk.tier > 0 || walk.next == walk.listeners.len()) {
                // Only the last completed task releases the phase barrier.
                if self.has_parked_turn_end_tasks() {
                    self.restore_first_live_choice();
                    return;
                }
                self.pending_turn_end_hooks = self.turn_end_join.take();
                continue;
            }
            if walk.tier == HOOKS.len() { return; }
            // Finish the in-flight callback's RNG iterations even after victory,
            // but Hook.cs:28-38 forbids starting listeners when over OR ending.
            if self.is_over_or_ending() {
                // Hook.cs:28-38 stops NEW listeners, not assigned tasks.
                // CombatManager.cs:1206-1216 joins every context before checking
                // victory. Keep an earlier seat's selector and in-flight RNG.
                if self.has_parked_turn_end_tasks() {
                    walk.tier = HOOKS.len();
                    walk.loaded = false;
                    walk.listeners.clear();
                    walk.next = 0;
                    self.turn_end_join = Some(walk);
                    self.restore_first_live_choice();
                } else {
                    // Last resumed task may still have unstarted card listeners.
                    // They are skipped, but its completed phase barrier must be
                    // released before CombatManager's CheckWinCondition.
                    self.turn_end_join = None;
                }
                return;
            }
            let hook = HOOKS[walk.tier];
            if !walk.loaded {
                for c in self.all_creatures() {
                    if walk.tier == 0 && c != walk.auto_post_owner { continue; }
                    if walk.tier == 0 && !self.is_player_taking_turn(c) { continue; }
                    walk.listeners.extend(self.listeners_of(c, hook).into_iter()
                        .filter(|&p| fool_dispatch::is_auto_post_play_power(self.powers[p as usize].id) == (walk.tier == 0))
                        .map(|p| TurnStartListener::Power(c, p)));
                    if walk.tier == 0 {
                        // CombatState.cs:272-327: powers/relics precede cards, and
                        // AllPiles keeps Hand, Draw, Discard, Exhaust, Play order.
                        if self.players.is_player(c) && self.players[c].hooks_active {
                            for k in self.pile_cards(c) {
                                if crate::card::auto_post_play_legacy_hooks(self.cards[k as usize].id) != 0 {
                                    walk.listeners.push(TurnStartListener::Card(k));
                                }
                            }
                        }
                        continue;
                    }
                    if self.players.is_player(c) && self.players[c].hooks_active {
                        for (r, relic) in self.run.relics.iter().enumerate() {
                            if relic.enabled && relic.owner == c
                                && relic_hook_mask(relic.id) & (1u128 << hook as u32) != 0 {
                                walk.listeners.push(TurnStartListener::Relic(r));
                            }
                        }
                    }
                }
                walk.loaded = true;
            }
            if walk.next == walk.listeners.len() {
                if walk.tier == 0 && (walk.auto_post_owner as usize) + 1 == self.players.len()
                    || walk.tier + 1 == HOOKS.len() {
                    if self.has_parked_turn_end_tasks() {
                        walk.tier += 1;
                        walk.loaded = false;
                        walk.listeners.clear();
                        walk.next = 0;
                        self.turn_end_join = Some(walk);
                        self.restore_first_live_choice();
                        return;
                    }
                    if walk.tier + 1 == HOOKS.len() { return; }
                }
                if walk.tier == 0 && (walk.auto_post_owner as usize) + 1 < self.players.len() {
                    walk.auto_post_owner += 1;
                } else {
                    walk.tier += 1;
                }
                walk.loaded = false;
                walk.listeners.clear();
                walk.next = 0;
                self.pending_turn_end_hooks = Some(walk);
                continue;
            }
            let listener = walk.listeners[walk.next];
            walk.next += 1;
            let owner = walk.auto_post_owner;
            self.pending_turn_end_hooks = Some(walk);
            match listener {
                TurnStartListener::Power(c, p) if self.cr(c).power_list().contains(&p) =>
                    self.power_event(p, c, hook, Ev::Side(Side::Player)),
                TurnStartListener::Relic(r) if self.run.relics[r].enabled
                    && self.players[self.run.relics[r].owner].hooks_active =>
                    self.relic_event(r, hook, Ev::Side(Side::Player)),
                TurnStartListener::Card(k) if self.card_listener_valid(k) =>
                    self.fire_card_after_auto_post_play(k, owner),
                _ => {}
            }
        }
    }

    /// `fire_after_energy_reset` (power removal after the first tier).
    pub fn fire_after_energy_reset(&mut self, owner: CId) {
        for p in self.listeners_of(owner, Hook::AfterEnergyReset) {
            self.power_event(p, owner, Hook::AfterEnergyReset, Ev::Creature(owner));
            if self.powers[p as usize].should_remove() && self.cr(owner).powers.contains(&p) {
                self.remove_power(owner, p);
            }
        }
        self.fire_relics_for_owner(Hook::AfterEnergyReset, Ev::Creature(owner), Some(owner));
        self.fire(Hook::AfterEnergyResetLate, Ev::Creature(owner), Some(owner));
    }

    pub fn fire_after_player_turn_start(&mut self, owner: CId) {
        self.fire_setup_hooks(owner, &[Hook::AfterPlayerTurnStartEarly,
            Hook::AfterPlayerTurnStart, Hook::AfterPlayerTurnStartLate],
            crate::combat::TurnStage::PostAfterPlayerTurnStart);
    }

    /// Stratagem.AfterShuffle awaits its own choice before the normal draw and
    /// AfterPlayerTurnStart callbacks. Other seated setup tasks remain runnable.
    pub(crate) fn defer_hand_draw_setup(&mut self, owner: CId, deferred: crate::choice::DeferredSetupChoice) {
        let walk = TurnStartWalk {
            owner, tier: 0, loaded: false, listeners: Vec::new(), next: 0,
            hooks: &[Hook::AfterPlayerTurnStartEarly, Hook::AfterPlayerTurnStart, Hook::AfterPlayerTurnStartLate],
            resume_stage: crate::combat::TurnStage::PostAfterPlayerTurnStart,
        };
        self.deferred_setup_choices.push((owner, Some(walk), deferred));
    }

    pub(crate) fn fire_setup_hooks(&mut self, owner: CId, hooks: &'static [Hook],
        resume_stage: crate::combat::TurnStage) {
        if self.pending_player_turn_hooks.is_some() {
            self.unported("concurrent player turn-start selectors require seat scheduler");
            return;
        }
        self.pending_player_turn_hooks = Some(TurnStartWalk {
            owner, tier: 0, loaded: false, listeners: Vec::new(), next: 0,
            hooks, resume_stage,
        });
        self.resume_player_turn_hooks();
    }

    /// C# Hook.AfterPlayerTurnStart awaits one listener before invoking the next.
    /// Store the current tier's snapshot/cursor across selectors; build later tiers
    /// only after previous callbacks finish, so newly added listeners are visible.
    pub(crate) fn resume_player_turn_hooks(&mut self) {
        while let Some(mut walk) = self.pending_player_turn_hooks.take() {
            if let Some(deferred) = self.signalled_setup_choice.take() {
                self.deferred_setup_choices.push((walk.owner, Some(walk), deferred));
                return;
            }
            if self.pending_choice.is_some() {
                self.pending_player_turn_hooks = Some(walk);
                return;
            }
            let hook = walk.hooks[walk.tier];
            if !walk.loaded {
                // Hook.cs:714-740 checks at each Early/normal/Late loop start,
                // not between callbacks or when a paused snapshot resumes.
                if self.is_over_or_ending() { return; }
                // C# CombatState.IterateHookListeners: snapshot the WHOLE combat, not
                // just the player whose turn starts. Contains is rechecked on resume.
                for c in self.all_creatures() {
                    walk.listeners.extend(self.listeners_of(c, hook).into_iter()
                        .map(|p| TurnStartListener::Power(c, p)));
                    if !self.players.is_player(c) {
                        walk.listeners.push(TurnStartListener::Monster(c));
                        continue;
                    }
                    if !self.players[c].hooks_active { continue; }
                    for (r, relic) in self.run.relics.iter().enumerate() {
                        if relic.enabled && relic.owner == c
                            && relic_hook_mask(relic.id) & (1u128 << hook as u32) != 0 {
                            walk.listeners.push(TurnStartListener::Relic(r));
                        }
                    }
                    // PotionModel and OrbModel (including all concrete subclasses)
                    // inherit no-op AfterPlayerTurnStart{Early,Late} callbacks.
                    // AllPiles order: Hand, Draw, Discard, Exhaust, Play.
                    for k in self.pile_cards(c) {
                        walk.listeners.push(TurnStartListener::Card(k));
                        if let Some(a) = self.cards[k as usize].cv.affliction {
                            walk.listeners.push(TurnStartListener::Affliction(k, a));
                        }
                        for &(name, _) in &self.cards[k as usize].enchantments {
                            walk.listeners.push(TurnStartListener::Enchantment(k, name));
                        }
                    }
                }
                walk.loaded = true;
            }
            if walk.next == walk.listeners.len() {
                if walk.tier + 1 == walk.hooks.len() { return; }
                walk.tier += 1;
                walk.loaded = false;
                walk.listeners.clear();
                walk.next = 0;
                self.pending_player_turn_hooks = Some(walk);
                continue;
            }
            let listener = walk.listeners[walk.next];
            walk.next += 1;
            let owner = walk.owner;
            self.pending_player_turn_hooks = Some(walk);
            match listener {
                TurnStartListener::Power(c, p) if self.cr(c).power_list().contains(&p) =>
                    self.power_event(p, c, hook, Ev::Creature(owner)),
                TurnStartListener::Relic(r) if self.run.relics[r].enabled
                    && self.players[self.run.relics[r].owner].hooks_active =>
                    self.relic_event(r, hook, Ev::Creature(owner)),
                // Bombardment.cs:44 is the only AfterAutoPrePlayPhaseEnteredEarly card;
                // Hook.cs:720-726 awaits it, so a choice it opens suspends this walk.
                TurnStartListener::Card(k) if self.card_listener_valid(k)
                    && hook == Hook::AfterAutoPrePlayPhaseEnteredEarly =>
                    self.fire_card_after_auto_pre_play_early(k, owner),
                // Imbued.AfterAutoPrePlayPhaseEntered awaits AutoPlay on its own card.
                // The snapshot cursor survives any selector opened by that play.
                TurnStartListener::Enchantment(k, crate::identity::EnchantmentId::Imbued)
                    if hook == Hook::AfterAutoPrePlayPhaseEntered
                        && self.cards[k as usize].owner == owner && self.players[owner].turn_number <= 1
                        && self.card_listener_valid(k)
                        && self.cards[k as usize].enchantments.iter().any(|&(id, _)| id == crate::identity::EnchantmentId::Imbued) => {
                    self.auto_play_card(k, None, false);
                }
                TurnStartListener::Card(k) if self.card_listener_valid(k) => {}
                TurnStartListener::Affliction(k, a) if self.card_listener_valid(k)
                    && self.cards[k as usize].cv.affliction == Some(a) => {}
                TurnStartListener::Enchantment(k, name) if self.card_listener_valid(k)
                    && self.cards[k as usize].enchantments.iter().any(|&(n, _)| n == name) => {}
                TurnStartListener::Monster(c) if self.all_creatures().contains(&c) => {}
                _ => {}
            }
        }
    }

    fn power_before_hand_draw(&mut self, p: PRef, owner: CId, turn_owner: CId) {
        // CreativeAi/SpectrumShift/ForegoneConclusion.BeforeHandDraw explicitly
        // return for another player. Do not mistake those no-ops for unported hooks.
        let hooks = power_catalog::get(self.powers[p as usize].id);
        if owner != turn_owner && hooks.owner_hand_draw_only {
            return;
        }
        match hooks.before_hand_draw {
            Some(run) => run(self, p, owner, turn_owner),
            None => self.unported("before_hand_draw"),
        }
    }

    pub fn fire_before_combat_start(&mut self) {
        self.fire(Hook::BeforeCombatStart, Ev::None, None);
        self.fire(Hook::BeforeCombatStartLate, Ev::None, None);
    }

    pub fn fire_after_combat_victory(&mut self) {
        self.fire(Hook::AfterCombatVictoryEarly, Ev::None, None);
        self.fire(Hook::AfterCombatVictory, Ev::None, None);
    }
}

impl Combat {
    pub(crate) fn chars_after_turn_end(&mut self, p: PRef, owner: CId, side: Side) -> bool {
        match power_catalog::get(self.powers[p as usize].id).character_after_turn_end {
            Some(run) => { run(self, p, owner, side); true },
            None => false,
        }
    }

    pub(crate) fn chars_modify_hand_draw(&mut self, p: PRef, draw: i32) -> Option<i32> {
        match power_catalog::get(self.powers[p as usize].id).character_modify_hand_draw {
            Some(run) => run(self, p, draw),
            None => None,
        }
    }

    pub(crate) fn chars_should_clear_block(&mut self, p: PRef, owner: CId, c: CId) -> Option<bool> {
        match power_catalog::get(self.powers[p as usize].id).character_should_clear_block {
            Some(run) => run(self, p, owner, c),
            None => None,
        }
    }
}
