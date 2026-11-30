//! B's dispatch of E's Fool content (0.113.0): `fool::powers`, `relics::fool_0113`,
//! `fool::potions` and `content::cards_fool`, called from the engine's hook points in
//! the C# listener order those points already follow.
use smallvec::SmallVec;

use crate::card::{CId, KRef};
use crate::combat::{Combat, Props};
use crate::creature::{PRef, Side};
use crate::fool::powers as fp;
use crate::hooks::{power_catalog, Ev};
use crate::tables::{Hook, PowerId};

/// Powers whose 0.113.0 bodies live in E's `fool::powers` (Models/Powers/*Power.cs).
pub(crate) fn is_fool_power(id: PowerId) -> bool {
    power_catalog::get(id).fool
}

/// SimpletonPower.AfterAutoPostPlayPhaseEntered shares Stampede's AutoPostPlay tier.
pub(crate) fn is_auto_post_play_power(id: PowerId) -> bool {
    power_catalog::get(id).auto_post_play
}

impl Combat {
    /// The C# CardPlay identity of `k`'s running play (0 outside a play).
    pub(crate) fn fool_play_id(&self, k: KRef) -> i32 {
        self.pending_play.iter().rev().find(|f| f.card == k).map_or(0, |f| f.play_id)
    }

    /// CombatManager's hook participants: the players taking this side turn
    /// (creaturesStartingTurn / playersEndingTurn) or the enemies (CombatManager.cs:742,805,1819,1894).
    pub(crate) fn fool_participants(&self, side: Side) -> SmallVec<[CId; 8]> {
        match side {
            Side::Player => (0..self.players.len() as CId).filter(|&p| self.is_player_taking_turn(p)).collect(),
            Side::Enemy => self.enemies.iter().copied().collect(),
        }
    }

    /// The side-turn history boundary, including every owner's melody history
    /// (CombatHistory entries are per side turn, not per player readiness).
    pub(crate) fn reset_side_turn_history(&mut self) {
        self.hist.reset_side_turn();
        for p in &mut self.players.0 {
            p.fool.melody.reset_side_turn();
        }
    }

    /// MelodyCmd history: CombatHistory.CardPlayStarted for the owner.
    pub(crate) fn fool_melody_started(&mut self, k: KRef, play_id: i32) {
        let tags = crate::fool::runtime::tags(self, k);
        let owner = self.cards[k as usize].owner;
        self.players[owner].fool.melody.start(play_id as u64, tags);
    }

    /// One Fool power callback. Returns false when `p` is not a Fool power.
    pub(crate) fn fool_power_event(&mut self, p: PRef, owner: CId, hook: Hook, ev: Ev) -> bool {
        let id = self.powers[p as usize].id;
        if !is_fool_power(id) {
            return false;
        }
        let handled = match (hook, ev) {
            (Hook::BeforeSideTurnStart, Ev::Side(side)) => {
                let participants = self.fool_participants(side);
                fp::before_side_turn_start(self, p, &participants)
            }
            (Hook::AfterSideTurnStart, Ev::Side(side)) => {
                let participants = self.fool_participants(side);
                fp::after_side_turn_start(self, p, &participants)
            }
            (Hook::AfterTurnEnd, Ev::Side(side)) => {
                let participants = self.fool_participants(side);
                fp::after_side_turn_end(self, p, side, &participants)
            }
            (Hook::BeforeCardPlayed, Ev::Card(k)) => {
                let play_id = self.fool_play_id(k);
                fp::before_card_played(self, p, k, play_id)
            }
            (Hook::AfterCardPlayed, Ev::Card(k)) => {
                let play_id = self.fool_play_id(k);
                fp::after_card_played(self, p, k, play_id)
            }
            (Hook::AfterPowerAmountChanged, Ev::PowerAmount { target, id: changed, amount, applier, source, instance }) => {
                match instance.or_else(|| self.find_power(target, changed)) {
                    Some(changed) => fp::after_power_amount_changed(self, p, changed, amount, applier, source),
                    None => true,
                }
            }
            (Hook::AfterCardGeneratedForCombat, Ev::Generated { card, creator, .. }) =>
                fp::after_card_generated(self, p, card, creator),
            (Hook::BeforeHandDraw, Ev::Creature(player)) => fp::before_hand_draw(self, p, player),
            (Hook::AfterPlayerTurnStart, Ev::Creature(player)) => fp::after_player_turn_start(self, p, player),
            // AttackCommand identity: begin_attack fires BeforeAttack after assigning
            // next_attack_id; finish_attack_hooks publishes completed_attack_id.
            (Hook::BeforeAttack, Ev::Attack { attacker, props, card, .. }) =>
                fp::before_attack(self, p, self.next_attack_id, attacker, props, card),
            (Hook::AfterAttack, Ev::Attack { .. }) => fp::after_attack(self, p, self.completed_attack_id),
            _ => power_catalog::get(id).fool_event.is_some_and(|run| run(self, p, owner, hook, ev)),
        };
        if !handled {
            self.unported("Fool power hook");
        }
        true
    }

    /// AfterDeath of Impaled/Compost/ShowOff; `fatal_allowed` is the dead creature's
    /// Powers.All(ShouldOwnerDeathTriggerFatal).
    pub(crate) fn fool_power_after_death(&mut self, p: PRef, dead: CId, source: Option<KRef>) -> bool {
        if !is_fool_power(self.powers[p as usize].id) {
            return false;
        }
        let fatal = self.should_owner_death_trigger_fatal(dead);
        if !fp::after_death(self, p, dead, fatal, source) {
            self.unported("Fool power after_death");
        }
        true
    }

    /// PowerCmd.Apply: BeforeApplied before attaching a fresh instance (TemporaryThornsPower).
    pub(crate) fn fool_before_applied(&mut self, id: PowerId, target: CId, amount: i32,
        applier: Option<CId>, source: Option<KRef>)
    {
        if let Some(run) = power_catalog::get(id).before_applied {
            run(self, id, target, amount, applier.unwrap_or(target), source);
        }
    }

    /// PowerCmd.Apply: AfterApplied of a fresh instance, before AfterPowerAmountChanged.
    pub(crate) fn fool_after_applied(&mut self, p: PRef) {
        if let Some(run) = power_catalog::get(self.powers[p as usize].id).after_applied {
            run(self, p);
        }
    }

    /// ModifyDamageAdditive of a Fool power (AimPower).
    pub(crate) fn fool_damage_additive(&self, p: PRef, dealer: Option<CId>, props: Props,
        source: Option<KRef>) -> Option<i32>
    {
        fp::damage_additive(self, p, dealer, props, source)
    }

    pub(crate) fn fool_damage_multiplicative(&self, p: PRef, target: Option<CId>, dealer: Option<CId>,
        props: Props, source: Option<KRef>) -> Option<f64>
    {
        fp::damage_multiplicative(self, p, target, dealer, props, source)
    }

    /// StretchPower.ModifyBlockAdditive's `gaveBonusBlock = true` on a real (CardPlay) query.
    pub(crate) fn fool_mark_block_bonus(&mut self, props: Props, card: Option<KRef>, play: i32) {
        if card.is_none() || play == 0 {
            return;
        }
        for c in self.all_creatures() {
            for p in self.cr(c).power_list() {
                if let Some(run) = power_catalog::get(self.powers[p as usize].id).after_real_block_query {
                    run(self, p, props, card, play);
                }
            }
        }
    }

    pub(crate) fn fool_modify_hand_draw(&self, p: PRef, player: CId, count: i32) -> Option<i32> {
        if !is_fool_power(self.powers[p as usize].id) { return None; }
        fp::modify_hand_draw(self, p, player, count)
    }

    pub(crate) fn fool_modify_play_count(&self, p: PRef, k: KRef, count: i32) -> Option<i32> {
        if !is_fool_power(self.powers[p as usize].id) { return None; }
        fp::modify_play_count(self, p, k, count)
    }

    pub(crate) fn fool_after_modifying_play_count(&mut self, p: PRef) -> bool {
        is_fool_power(self.powers[p as usize].id) && fp::after_modifying_play_count(self, p)
    }

    /// EncorePower.ShouldPlay over every creature's Encore listeners.
    pub(crate) fn fool_should_play(&self, k: KRef) -> bool {
        self.all_creatures().into_iter().all(|c| self.cr(c).power_list().into_iter()
            .all(|p| fp::should_play(self, p, k) != Some(false)))
    }

    /// TryModifyEnergyCostInCombat (card listeners: Coda, Limbs of Cho) or ...Late
    /// (Ensemble powers on any creature).
    pub(crate) fn fool_modify_card_cost(&self, k: KRef, cost: i32, late: bool) -> i32 {
        if !late {
            return crate::content::cards_fool::energy_cost(self, k, cost);
        }
        let mut cost = cost;
        for c in self.all_creatures() {
            for p in self.cr(c).power_list() {
                if let Some(v) = fp::modify_cost(self, p, k, cost) { cost = v; }
            }
        }
        cost
    }
}
