//! r7 `core/damage.py` (calculate/apply), attack contexts, death and combat end.

use crate::card::{CId, KRef};
use crate::creature::PRef;
use arrayvec::ArrayVec;
use smallvec::SmallVec;
use crate::combat::*;
use crate::creature::Side;
use crate::hooks::Ev;
use crate::tables::*;

#[derive(Clone, Debug)]
pub(crate) struct MonsterAttackWalk {
    attacker: CId, base: i32, hits: i32,
    pub(crate) card: Option<KRef>,
    /// Owner token of the walk's AttackCommand; a resumed walk hits under it.
    pub(crate) scope: u32,
    targets: Vec<CId>, next: usize, started: bool,
    killed: Vec<CId>, suck: Option<PRef>,
    callbacks: Vec<DamageCallback>,
    applied: bool,
    tail: MonsterAttackTail,
}

#[derive(Clone, Debug)]
enum MonsterAttackTail { None, Strength(i32), WaterfallStomp }

pub(crate) type PostAttackFn = fn(&mut Combat, KRef, Option<CId>, &PostAttackArgs);

/// Values a card OnPlay computed before its awaited attack.
#[derive(Clone, Debug, Default)]
pub(crate) struct PostAttackArgs {
    pub(crate) n: i32,
    pub(crate) creatures: Vec<CId>,
    pub(crate) powers: Vec<crate::creature::Power>,
    /// The awaited AttackCommand's Results, filled in once it has finished.
    pub(crate) results: Vec<AttackHit>,
    /// Where an awaited CreatureCmd.Damage's own results start in its command's Results.
    pub(crate) results_from: usize,
}

impl PostAttackArgs {
    /// `attackCommand.Results.SelectMany(r => r).Any(r => r.WasTargetKilled)`.
    pub(crate) fn any_target_killed(&self) -> bool {
        self.results.iter().any(|r| r.was_target_killed)
    }
}

/// A card OnPlay continuation parked behind its unfinished awaited damage.
#[derive(Clone, Debug)]
pub(crate) struct PostAttack {
    pub(crate) run: PostAttackFn,
    pub(crate) card: KRef,
    pub(crate) target: Option<CId>,
    pub(crate) args: PostAttackArgs,
    /// Awaited an AttackCommand: finish it (Hook.AfterAttack) before `run`. Otherwise the
    /// await was a `CreatureCmd.Damage`, and any command it belongs to continues in `run`.
    pub(crate) finish_attack: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct DamageCallback {
    target: CId, damage: i32, blocked: i32, hp_lost: i32,
    props: Props, dealer: Option<CId>, was_block_broken: bool, was_fully_blocked: bool,
    was_killed: bool, kill: bool, card_source: Option<KRef>,
}

impl Combat {
    // ───────────────────────────── attack contexts ─────────────────────────────

    /// A fresh owner token (`attack_scope`) for code about to run.
    pub(crate) fn new_attack_scope(&mut self) -> u32 {
        self.next_attack_scope += 1;
        self.next_attack_scope
    }

    /// Runs `f` as the owner of its own AttackCommands: code nested in a hook or a damage
    /// callback neither joins nor finishes the enclosing code's command, and a command `f`
    /// issued is finished when `f` returns, as each C# caller awaits its own command.
    pub(crate) fn in_attack_scope<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let scope = self.new_attack_scope();
        let outer = std::mem::replace(&mut self.attack_scope, scope);
        let out = f(self);
        self.flush_pending_attack();
        self.attack_scope = outer;
        out
    }

    /// `flush_pending_attack` for the code that owns `scope` (a resumed play or walk).
    pub(crate) fn flush_scope_attack(&mut self, scope: u32) -> Vec<AttackHit> {
        let outer = std::mem::replace(&mut self.attack_scope, scope);
        let results = self.flush_pending_attack();
        self.attack_scope = outer;
        results
    }

    /// The running code's own unfinished AttackCommand.
    fn scope_attack(&self) -> Option<usize> {
        self.attack_stack.iter().rposition(|a| a.scope == self.attack_scope)
    }

    /// The Results so far of the running code's own unfinished command (AttackContext).
    pub(crate) fn scope_attack_results(&self) -> &[AttackHit] {
        self.scope_attack().map_or(&[], |a| &self.attack_stack[a].results)
    }

    /// A new AttackCommand owned by the running code, then its Hook.BeforeAttack.
    pub(crate) fn begin_attack(&mut self, attacker: Option<CId>, target: Option<CId>, props: Props, card: Option<KRef>) {
        self.push_attack(attacker, target, props, card, true);
    }

    /// AttackContext.CreateAsync: a TargetingAllOpponents command from the card, then its
    /// Hook.BeforeAttack. Its hits are plain CreatureCmd.Damage calls, so the owner is not
    /// IsAttacking and disposing the context runs only Hook.AfterAttack.
    pub(crate) fn begin_attack_context(&mut self, k: KRef) {
        self.push_attack(Some(self.cards[k as usize].owner), None, Props::MOVE, Some(k), false);
    }

    fn push_attack(&mut self, attacker: Option<CId>, target: Option<CId>, props: Props, card: Option<KRef>, attacking: bool) {
        self.next_attack_id += 1;
        let attacker_was_dead = attacker.is_some_and(|a| self.cr(a).is_dead());
        self.attack_stack.push(AttackCtx { id: self.next_attack_id, attacker, target, props, card,
            scope: self.attack_scope, base_damage: None, results: Vec::new(), attacker_was_dead, attacking });
        // fire: core/combat.py:712-716
        self.fire(Hook::BeforeAttack, Ev::Attack { attacker, target, props, card }, None);
    }

    /// AttackCommand.Execute of a card whose hit count resolved to zero: Hook.BeforeAttack and
    /// Hook.AfterAttack still run (a Vigor bound to the command is spent).
    pub(crate) fn begin_card_attack_without_hits(&mut self, k: KRef) {
        let owner = self.cards[k as usize].owner;
        if self.is_over_or_ending() || self.cr(owner).is_dead() || self.scope_attack().is_some() { return; }
        self.begin_attack(Some(owner), None, Props::MOVE, Some(k));
    }

    /// `_ensure_pending_attack_context`: the running code's command, begun on its first hit.
    fn ensure_pending_attack(&mut self, attacker: Option<CId>, target: CId, props: Props) -> usize {
        if let Some(a) = self.scope_attack() {
            return a;
        }
        self.begin_attack(attacker, Some(target), props, self.active_card);
        self.scope_attack().expect("begun AttackCommand")
    }

    /// `flush_pending_attack_context`: finishes the running code's own command and returns
    /// its Results (empty when it has none, or while its parked walk still has hits left).
    pub fn flush_pending_attack(&mut self) -> Vec<AttackHit> {
        let scope = self.attack_scope;
        if self.pending_monster_attacks.iter().any(|(_, walk)| walk.scope == scope) {
            return Vec::new();
        }
        let Some(a) = self.scope_attack() else { return Vec::new() };
        let attack = self.attack_stack.remove(a);
        self.finish_attack_hooks(attack)
    }

    /// A card OnPlay's statements after `await AttackCommand.Execute`: they run once every
    /// hit, its damage callbacks and Hook.AfterAttack have finished. When those callbacks
    /// open a choice, the attack stays parked and the continuation waits on the card's
    /// PendingPlay frame until `resume_pending_play` completes the attack.
    pub(crate) fn after_card_attack(&mut self, k: KRef, target: impl Into<Option<CId>>, run: PostAttackFn) {
        self.after_card_attack_with(k, target, PostAttackArgs::default(), run);
    }

    /// `after_card_attack` with values the OnPlay captured before the attack.
    pub(crate) fn after_card_attack_with(&mut self, k: KRef, target: impl Into<Option<CId>>, args: PostAttackArgs, run: PostAttackFn) {
        self.after_card_await(k, target.into(), args, run, true);
    }

    /// A card OnPlay's statements after `await CreatureCmd.Damage`: they run once that damage
    /// and all its callbacks have finished, parked like `after_card_attack` when a callback
    /// opens a choice. An AttackContext the damage was a hit of stays open for `run`.
    pub(crate) fn after_card_damage(&mut self, k: KRef, target: impl Into<Option<CId>>, args: PostAttackArgs, run: PostAttackFn) {
        self.after_card_await(k, target.into(), args, run, false);
    }

    fn after_card_await(&mut self, k: KRef, target: Option<CId>, mut args: PostAttackArgs, run: PostAttackFn, finish_attack: bool) {
        if finish_attack && self.pending_choice.is_none() {
            args.results = self.flush_pending_attack();
        }
        if self.fault.is_some() { return; }
        if self.pending_choice.is_some() {
            let frame = self.pending_play.iter_mut().rev().find(|f| f.card == k)
                .expect("card damage suspended without PendingPlay");
            debug_assert!(frame.post_attack.is_none());
            frame.post_attack = Some(PostAttack { run, card: k, target, args, finish_attack });
            return;
        }
        run(self, k, target, &args);
    }

    /// AttackCommand.Results belongs to the command, not the attacker/power.
    /// Preserve an outer command's results while AfterAttack launches a nested one.
    /// Hook.AfterAttack's model source is the command's own card. Returns the Results.
    pub(crate) fn finish_attack_hooks(&mut self, attack: AttackCtx) -> Vec<AttackHit> {
        let results = attack.results.clone();
        let outer = std::mem::replace(&mut self.completed_attack_results, attack.results);
        let outer_id = std::mem::replace(&mut self.completed_attack_id, attack.id);
        // fire: core/combat.py:728
        self.fire(
            Hook::AfterAttack,
            Ev::Attack {
                attacker: attack.attacker,
                target: attack.target,
                props: attack.props,
                card: attack.card,
            },
            None,
        );
        self.completed_attack_id = outer_id;
        self.completed_attack_results = outer;
        if let Some(attacker) = attack.attacker && attack.attacking && !attack.attacker_was_dead {
            self.finish_attack_command_death(attacker);
        }
        results
    }

    /// `calculate_damage(base, dealer, target, props, combat)`.
    pub fn calculate_damage(&mut self, base: i32, dealer: Option<CId>, target: CId, props: Props) -> i32 {
        if dealer.is_some() {
            let a = self.ensure_pending_attack(dealer, target, props);
            self.attack_stack[a].base_damage = Some(base);
        }
        let card = self.active_card;
        self.modify_damage(base, dealer, target, props, card)
    }

    /// `calculate_block(base, target, props, combat, card_source)`.
    pub fn calculate_block(&mut self, base: i32, target: CId, props: Props, card: Option<KRef>) -> i32 {
        self.modify_block(base, target, props, card)
    }

    /// Creature-side HP change hook (`fire_after_current_hp_changed`).
    pub(crate) fn after_hp_changed(&mut self, c: CId, delta: i32) {
        self.fire(Hook::AfterCurrentHpChanged, Ev::HpChanged { creature: c, delta }, None);
    }

    pub fn heal(&mut self, c: CId, amount: i32) -> i32 {
        let cr = &self.creatures[c as usize];
        if amount <= 0 || cr.is_dead() {
            return 0;
        }
        let public_before=crate::between::PublicState::of(cr);
        let before = cr.hp;
        let cr = &mut self.creatures[c as usize];
        cr.hp = (cr.hp + amount).min(cr.max_hp);
        let healed = cr.hp - before;
        self.record_public_heal(c,"heal",public_before,amount);
        if healed > 0 && !self.is_over {
            self.after_hp_changed(c, healed);
        }
        healed
    }

    /// CreatureCmd.Damage(..., ModifyDamageHookType.Cap) on an already-calculated amount
    /// (RainShot.cs:75, Omnislice.cs:39): only damage caps apply, no second
    /// additive/multiplicative pass.
    pub fn deal_cap_only_damage(&mut self, dealer: CId, target: CId, amount: i32, props: Props,
        source: Option<KRef>)
    {
        let damage = self.cap_damage(amount, Some(dealer), target, props);
        self.apply_damage_with_card_source(target, damage, props, Some(dealer), source);
    }

    /// CreatureCmd.SetCurrentHp (Commands/CreatureCmd.cs:907-923): HP = min(amount, MaxHp),
    /// AfterCurrentHpChanged(amount - old) when amount != old, then Kill (no card source)
    /// if dead.
    pub fn set_current_hp(&mut self, target: CId, amount: i32) {
        let before = self.cr(target).hp;
        let cr = &mut self.creatures[target as usize];
        cr.hp = amount.min(cr.max_hp);
        if amount != before {
            self.after_hp_changed(target, amount - before);
        }
        if self.cr(target).is_dead() {
            self.kill_creature(target);
        }
    }

    /// `apply_damage(target, damage, props, combat, dealer)`; returns hp lost.
    pub fn apply_damage(&mut self, target: CId, damage: i32, props: Props, dealer: Option<CId>) -> i32 {
        self.apply_damage_result(target, damage, props, dealer).hp_lost
    }

    /// CreatureCmd.Damage returns an immutable result; nested damage hooks may overwrite
    /// last_damage, so cards such as Blight Strike must not read that shared scratch value.
    pub(crate) fn apply_damage_result(&mut self, target: CId, damage: i32, props: Props, dealer: Option<CId>) -> DamageOut {
        let source = if props.is_powered_attack() { self.active_card } else { None };
        self.apply_damage_result_with_source(target, damage, props, dealer, source)
    }

    /// C# CreatureCmd.Damage's cardSource belongs to this hit, not an enclosing play.
    pub fn apply_damage_with_card_source(&mut self, target: CId, damage: i32, props: Props,
        dealer: Option<CId>, card_source: Option<KRef>) -> i32
    {
        self.apply_damage_result_with_source(target, damage, props, dealer, card_source).hp_lost
    }

    pub(crate) fn apply_damage_result_with_source(&mut self, target: CId, damage: i32, props: Props,
        dealer: Option<CId>, card_source: Option<KRef>) -> DamageOut
    {
        let _damage = self.orb_trace("damage", Some(target));
        let defer_kill = std::mem::take(&mut self.defer_kill);
        if !self.can_hit(target) {
            return DamageOut::default();
        }
        // CreatureCmd.cs:147-264: only this command's results join its batch.
        // BeforeDamageReceived (Thorns) awaits a separate nested command,
        // including its AfterDamageReceived/Slippery callbacks.
        let callbacks = self.collect_damage_callbacks.take();
        let unblockable = props.has(Props::UNBLOCKABLE);
        // CreatureCmd.GetDamageResults (0.114.0) dry-runs every DamageResult before
        // BeforeDamageReceived; ApplyDamageResults then applies those amounts.
        // WuppysLoyaltyPower.ModifyPreBlockDamageTarget sends powered attacks on the pet
        // owner to a living Wuppy before block; HpLossHookPhase.BeforeWuppy has no listeners,
        // and the overkill continues.
        let wuppy = self.wuppy(target).filter(|&w| props.is_powered_attack() && self.cr(w).is_alive());
        let wuppy_lost = wuppy.map_or(0, |w| damage.min(self.cr(w).hp).max(0));
        let wuppy_overkill = (damage - wuppy_lost).max(0);
        let mut remaining = if wuppy.is_some() { wuppy_overkill } else { damage };
        // Pets consume their owner's block, even when targeted directly.
        let block_owner = self.cr(target).pet_owner.unwrap_or(target);
        let blocked = if unblockable { 0 } else { self.cr(block_owner).block.min(remaining).max(0) };
        let was_block_broken = self.cr(target).block <= blocked && blocked > 0;
        remaining -= blocked;
        // AfterModifyingHpLostBeforeOsty listeners only Flash.
        let mut before_osty = Vec::new();
        if remaining > 0 {
            // fire: core/hooks.py:362 (powers), core/hooks.py:462 (relics)
            remaining = self.modify_hp_lost_phase(remaining, target, dealer, props, true, card_source, &mut before_osty);
        }
        let (mut after_osty, mut after_osty_spill) = (Vec::new(), Vec::new());
        // C# DieForYouPower.ModifyUnblockedDamageTarget: only powered attacks redirect.
        let receiver = if props.is_powered_attack() {
            self.osty(target).filter(|&o| self.cr(o).is_alive() && self.has_power(o, PowerId::DieForYou)).unwrap_or(target)
        } else {
            target
        };
        remaining = self.modify_hp_lost_phase(remaining, receiver, dealer, props, false, card_source, &mut after_osty);
        let fully_blocked = !unblockable && (blocked > 0 || self.cr(target).block > 0) && remaining == 0;
        let redirected = receiver != target;
        let receiver_lost = remaining.min(self.cr(receiver).hp).max(0);
        let receiver_overkill = (remaining - receiver_lost).max(0);
        // The original target's own result after Osty's overkill.
        let (hp_lost, overkill) = if redirected {
            let spill = self.modify_hp_lost_phase(receiver_overkill, target, dealer, props, false, card_source, &mut after_osty_spill);
            let lost = spill.min(self.cr(target).hp).max(0);
            (lost, (spill - lost).max(0))
        } else {
            (receiver_lost, receiver_overkill)
        };
        // DamageResults.blockRedirect: a directly hit pet's owner gets its own result.
        let block_redirect = !redirected && block_owner != target;

        // BeforeDamageReceived (Thorns) awaits a separate nested command,
        // including its AfterDamageReceived/Slippery callbacks.
        self.end_defer_depth += 1;
        // fire: core/damage.py:220
        self.fire(Hook::BeforeDamageReceived, Ev::Damage { target, dealer, card_source, amount: damage, total_damage: damage, blocked_damage: 0, props, was_block_broken: false }, None);
        self.end_defer_depth -= 1;

        // ApplyDamageResults: Wuppy, block, Osty, then the original target.
        let before = crate::between::PublicState::of(self.cr(target));
        let block_before = self.cr(block_owner).block;
        let lose_hp = |c: &mut Self, who: CId, amount: i32| {
            let alive = c.cr(who).hp > 0;
            let lost = amount.min(c.cr(who).hp).max(0);
            c.cr_mut(who).hp -= lost;
            alive && amount > 0 && c.cr(who).hp == 0
        };
        let wuppy_hit = wuppy.map(|w| {
            let state = crate::between::PublicState::of(self.cr(w));
            lose_hp(self, w, wuppy_lost);
            (w, state)
        });
        {
            let _block = self.orb_trace("block", Some(block_owner));
            self.cr_mut(block_owner).damage_block(blocked, unblockable);
            if block_owner != target {
                self.cr_mut(target).damage_block(blocked, unblockable);
            }
        }
        let receiver_before = crate::between::PublicState::of(self.cr(receiver));
        let receiver_killed = redirected && lose_hp(self, receiver, receiver_lost);
        self.after_modifying_hp_lost_after_osty(&after_osty);
        let was_killed = lose_hp(self, target, hp_lost);
        self.after_modifying_hp_lost_after_osty(&after_osty_spill);

        // CreatureCmd.Damage records and dispatches DamageResults.AllResults() in order:
        // original, blockRedirect, preBlockRedirect (Wuppy), unblockedRedirect (Osty).
        for who in [Some(target), block_redirect.then_some(block_owner)].into_iter().flatten() {
            if self.players.is_player(who) {
                self.hist.damage_received_turns.push((who, self.players[who].turn_number, fully_blocked));
            }
        }
        self.record_damage_hit(target, target, block_owner, before, block_before, damage, blocked, hp_lost, overkill, props, dealer);
        if let Some((w, state)) = wuppy_hit {
            self.record_damage_hit(w, target, block_owner, state, block_before, wuppy_lost + wuppy_overkill, 0, wuppy_lost, wuppy_overkill, props, dealer);
        }
        if redirected {
            self.record_damage_hit(receiver, target, block_owner, receiver_before, block_before, damage, 0, receiver_lost, receiver_overkill, props, dealer);
        }
        self.collect_damage_callbacks = callbacks;
        let single = !redirected && !block_redirect && wuppy.is_none();
        let batch_kill = !defer_kill && !single;
        // One Kill batch after every callback: checking defeat between them would see
        // zero HP before ShouldDieLate runs.
        if batch_kill { self.damage_depth += 1; }
        // CreatureCmd.GetDamageResults: the original and blockRedirect results carry
        // WasFullyBlocked; the Wuppy and Osty redirect results keep the default false.
        self.finish_damage(target, damage, blocked, hp_lost, overkill, props, dealer, was_block_broken, fully_blocked,
            single && was_killed && !defer_kill, card_source);
        if block_redirect {
            self.finish_damage(block_owner, damage, blocked, 0, 0, props, dealer, was_block_broken, fully_blocked, false, card_source);
        }
        if let Some(w) = wuppy {
            self.finish_damage(w, wuppy_lost, 0, wuppy_lost, wuppy_overkill, props, dealer, false, false, false, card_source);
        }
        if redirected {
            self.finish_damage(receiver, damage, 0, receiver_lost, receiver_overkill, props, dealer, false, false, false, card_source);
        }
        if batch_kill {
            let wuppy_killed = wuppy.filter(|&w| self.cr(w).is_dead());
            let killed = [was_killed.then_some(target), wuppy_killed, receiver_killed.then_some(receiver)];
            for who in killed.into_iter().flatten() {
                if self.cr(who).is_dead() {
                    self.kill_creature_with_source(who, card_source);
                }
            }
            self.damage_depth -= 1;
            self.check_combat_end();
        }
        DamageOut { blocked, hp_lost, overkill }
    }

    fn finish_damage(&mut self, target: CId, damage: i32, blocked: i32, hp_lost: i32,
                     overkill: i32, props: Props, dealer: Option<CId>, was_block_broken: bool, was_fully_blocked: bool,
                     kill: bool, card_source: Option<KRef>) {
        let was_killed = self.cr(target).is_dead();
        // r7 DamageResult of this hit (total_damage = blocked + unblocked; overkill beyond hp).
        self.last_damage = DamageOut { blocked, hp_lost, overkill };
        // record_damage_event (r7 core/damage.py:253): unblocked_damage = hp_lost.
        self.hist.damage.push(DamageEvent { dealer, target, props, unblocked: hp_lost });
        // fire: core/damage.py:244-246
        // The receiver was alive (can_hit), so it was killed iff this hit took its last HP.
        self.power_record_attack_damage_result(dealer, props, AttackHit { receiver: target, blocked,
            unblocked: hp_lost, overkill, was_target_killed: hp_lost > 0 && was_killed });
        let callback = DamageCallback { target, damage, blocked, hp_lost, props,
            dealer, was_block_broken, was_fully_blocked, was_killed, kill, card_source };
        if let Some(callbacks) = self.collect_damage_callbacks.as_mut() {
            callbacks.push(callback);
            return;
        }
        self.finish_damage_callbacks(callback);
    }

    fn finish_damage_callbacks(&mut self, callback: DamageCallback) {
        self.in_attack_scope(|c| c.run_damage_callbacks(callback));
    }

    fn run_damage_callbacks(&mut self, callback: DamageCallback) {
        let DamageCallback { target, damage, blocked, hp_lost, props, dealer,
            was_block_broken, was_fully_blocked, was_killed, kill, card_source } = callback;
        if was_block_broken {
            // fire: core/damage.py:254-258
            self.power_after_block_broken(target);
        }
        if hp_lost > 0 {
            self.after_hp_changed(target, -hp_lost);
        }
        // CreatureCmd.Damage: update the dealer's run metric after HP-change
        // callbacks and before AfterDamageGiven, including all damage props.
        if let Some(owner) = dealer
            && self.players.is_player(owner) && !self.players.is_player(target) {
            self.player_damage_dealt[owner as usize] += hp_lost;
        }
        // relic fire: core/hooks.py:1104
        let outer_fully_blocked = std::mem::replace(&mut self.damage_given_fully_blocked, was_fully_blocked);
        self.fire(
            Hook::AfterDamageGiven,
            // C# DamageResult.TotalDamage excludes overkill and uses post-HP-loss modifiers.
            Ev::Damage { target, dealer, card_source, amount: hp_lost, total_damage: blocked + hp_lost, blocked_damage: blocked, props, was_block_broken },
            None,
        );
        self.damage_given_fully_blocked = outer_fully_blocked;
        if !was_killed || !self.cr(target).is_dead() {
            // relic fire: core/hooks.py:1112
            self.fire(
                Hook::AfterDamageReceived,
                Ev::Damage { target, dealer, card_source, amount: hp_lost, total_damage: damage, blocked_damage: blocked, props, was_block_broken },
                None,
            );
        }
        if was_killed && kill {
            self.kill_creature_with_source(target, card_source);
        }
    }

    /// `CombatState.deal_damage(dealer, target, amount, props)` (powers/relics): an attack
    /// context around calculate + apply when there is a dealer; combat end deferred until done.
    pub fn deal_damage(&mut self, dealer: Option<CId>, target: CId, amount: i32, props: Props) {
        let _attack = self.orb_trace("attack", Some(target));
        // CreatureCmd.Damage has no IsOverOrEnding early return: an awaited
        // command (e.g. Corrupted.OnPlay after a killing hit) still loses HP.
        // A dead dealer/receiver is checked below, independently of combat end.
        self.damage_depth += 1;
        match dealer {
            None => {
                if !self.cr(target).is_dead() {
                    self.apply_damage(target, amount, props, None);
                }
            }
            // Its own command, finished on return, never the enclosing code's.
            // A power's CreatureCmd.Damage never sets IsAttacking on its dealer.
            Some(d) if !self.cr(d).is_dead() => self.in_attack_scope(|c| {
                c.push_attack(Some(d), Some(target), props, c.active_card, false);
                if !c.cr(target).is_dead() {
                    let dmg = c.calculate_damage(amount, Some(d), target, props);
                    c.apply_damage(target, dmg, props, Some(d));
                }
            }),
            Some(_) => {}
        }
        self.damage_depth -= 1;
        if self.damage_depth == 0 {
            self.check_combat_end();
        }
    }

    /// `CreatureCmd.Damage(target, amount, props, dealer, cardSource)` outside any
    /// AttackCommand: the dealer is not IsAttacking, no Before/AfterAttack fires, and its
    /// Results join no enclosing command. A dead dealer deals nothing. Returns HP lost.
    pub(crate) fn plain_damage(&mut self, dealer: Option<CId>, target: CId, amount: i32, props: Props, card_source: Option<KRef>) -> i32 {
        if dealer.is_some_and(|d| self.cr(d).is_dead()) {
            return 0;
        }
        self.in_attack_scope(|c| {
            let damage = c.modify_damage(amount, dealer, target, props, card_source);
            c.apply_damage_with_card_source(target, damage, props, dealer, card_source)
        })
    }

    /// Card helper `_deal_damage_to_target`.
    pub fn deal_card_damage(&mut self, k: KRef, target: CId) {
        let owner = self.cards[k as usize].owner;
        if self.cr(owner).is_dead() {
            return;
        }
        let base = self.cards[k as usize].damage.unwrap_or(0);
        let dmg = self.calculate_damage(base, Some(owner), target, Props::MOVE);
        self.apply_damage_with_card_source(target, dmg, Props::MOVE, Some(owner), Some(k));
    }

    /// Card helper `_gain_block`.
    pub fn gain_card_block(&mut self, k: KRef) {
        let owner = self.cards[k as usize].owner;
        let _block = self.orb_trace("gain_block", Some(owner));
        if self.is_over_or_ending() || self.cr(owner).is_dead() {
            return;
        }
        let base = self.cards[k as usize].block.unwrap_or(0);
        let block = self.calculate_block(base, owner, Props::MOVE, Some(k));
        let before = self.cr(owner).block;
        self.gain_recorded_block(owner,block);
        let gained = self.cr(owner).block - before;
        if gained > 0 {
            self.record_block_gained_event(owner, Props::MOVE, Some(k));
            // fire: cards/effects.py:115
            self.fire(Hook::AfterBlockGained, Ev::BlockGained { creature: owner, amount: gained }, None);
        }
    }

    /// Monster helper `gain_move_block`.
    pub fn gain_move_block(&mut self, c: CId, amount: i32) {
        let _block = self.orb_trace("gain_block", Some(c));
        if self.is_over_or_ending() {
            return;
        }
        let block = self.calculate_block(amount, c, Props::MOVE, None);
        let before = self.cr(c).block;
        self.gain_recorded_block(c,block);
        let gained = self.cr(c).block - before;
        if gained > 0 {
            self.record_block_gained_event(c, Props::MOVE, None);
            // fire: monsters/block.py:25
            self.fire(Hook::AfterBlockGained, Ev::BlockGained { creature: c, amount: gained }, None);
        }
    }

    /// A monster move's `PowerCmd.Apply<T>(targets, ..)` with `targets = CombatState.PlayerCreatures`
    /// (`MonsterModel.PerformMove`; also `GetOpponentsOf(monster)`): every player creature in
    /// `Players` order, dead ones included (`Creature.CanReceivePowers` does not check life).
    pub fn monster_power_to_players(&mut self, monster: CId, id: PowerId, amount: i32) {
        for p in 0..self.players.len() as CId {
            self.apply_power_to(p, id, amount, Some(monster));
        }
    }

    /// `DamageCmd.Attack(..).FromMonster(m)` (Commands/Builders/AttackCommand.cs `Execute`): each
    /// hit targets every living player creature (`CombatState.PlayerCreatures`, pets excluded),
    /// damaged one by one in `Players` order (`CreatureCmd.Damage`); a dead attacker stops.
    pub fn monster_attack_players(&mut self, attacker: CId, base: i32, hits: i32) {
        self.start_monster_attack(attacker, base, hits, MonsterAttackTail::None);
    }

    /// CubexConstruct.cs:138-149 awaits the attack before gaining Strength.
    pub(crate) fn monster_attack_players_then_strength(&mut self, attacker: CId, base: i32, hits: i32, strength_after: i32) {
        self.start_monster_attack(attacker, base, hits, MonsterAttackTail::Strength(strength_after));
    }

    /// WaterfallGiant.cs:243-250 awaits every received callback before Weak/Steam.
    pub(crate) fn monster_stomp_players(&mut self, attacker: CId, base: i32) {
        self.start_monster_attack(attacker, base, 1, MonsterAttackTail::WaterfallStomp);
    }

    fn start_monster_attack(&mut self, attacker: CId, base: i32, hits: i32, tail: MonsterAttackTail) {
        let mut walk = MonsterAttackWalk { attacker, base, hits, targets: Vec::new(),
            card:None, scope: self.attack_scope,
            next: 0, started: false, killed: Vec::new(), suck: None,
            callbacks: Vec::new(), applied: false, tail };
        if !self.resume_monster_attack(&mut walk) {
            self.pending_monster_attacks.push((self.pending_play.len(), walk));
        }
    }

    /// AttackCommand.TargetingAllOpponents -> CreatureCmd.Damage(targets).
    /// Reuse the same resumable apply/callback/death batch as monster attacks.
    pub(crate) fn deal_card_damage_all(&mut self,card:KRef) {
        let base=self.cards[card as usize].damage.unwrap_or(0);
        self.deal_card_damage_all_hits(card,base,1);
    }

    /// `hits` batched CreatureCmd.Damage calls on every hittable enemy, each applying every
    /// target, then running every callback, then one Kill batch; targets are re-read per hit.
    pub(crate) fn deal_card_damage_all_hits(&mut self,card:KRef,base:i32,hits:i32) {
        let mut walk=MonsterAttackWalk {
            attacker:self.cards[card as usize].owner,
            base,hits,card:Some(card),
            scope:self.attack_scope,
            targets:Vec::new(),next:0,started:false,killed:Vec::new(),suck:None,
            callbacks:Vec::new(),applied:false,tail:MonsterAttackTail::None,
        };
        if !self.resume_monster_attack(&mut walk) {
            self.pending_monster_attacks.push((self.pending_play.len(),walk));
        }
    }

    pub(crate) fn resume_monster_attack(&mut self, walk: &mut MonsterAttackWalk) -> bool {
        let outer = std::mem::replace(&mut self.attack_scope, walk.scope);
        let done = self.run_monster_attack(walk);
        self.attack_scope = outer;
        done
    }

    fn run_monster_attack(&mut self, walk: &mut MonsterAttackWalk) -> bool {
        while walk.hits > 0 {
            if !walk.started {
                if self.cr(walk.attacker).is_dead() || self.is_over { break; }
                walk.targets = if walk.card.is_some() {self.hittable_enemies().to_vec()}
                    else {self.living_players().to_vec()};
                if walk.targets.is_empty() { break; }
                walk.next = 0;
                walk.killed.clear();
                walk.suck = self.find_power(walk.attacker, PowerId::Suck);
                if let Some(s) = walk.suck { self.powers[s as usize].vars[2] = 1; }
                walk.started = true;
            }
            // CreatureCmd.cs:147-264 applies every target before the callback
            // loop at 267-299. Each hit owns its immutable ordered results.
            if !walk.applied {
              self.collect_damage_callbacks = Some(Vec::new());
              for p in walk.targets.iter().copied() {
                if self.cr(p).is_dead() { continue; }
                let dmg = self.calculate_damage(walk.base, Some(walk.attacker), p, Props::MOVE);
                self.defer_kill = true;
                if let Some(card)=walk.card {
                    self.apply_damage_with_card_source(p,dmg,Props::MOVE,Some(walk.attacker),Some(card));
                } else {self.apply_damage(p, dmg, Props::MOVE, Some(walk.attacker));}
              }
              walk.callbacks = self.collect_damage_callbacks.take().unwrap();
              walk.applied = true;
            }
            while let Some(callback) = walk.callbacks.get(walk.next).cloned() {
                walk.next += 1;
                let target = callback.target;
                let was_killed = callback.was_killed && callback.hp_lost > 0;
                self.damage_depth += 1;
                self.finish_damage_callbacks(callback);
                self.damage_depth -= 1;
                if was_killed && self.cr(target).is_dead() {
                    walk.killed.push(target);
                }
                if self.pending_choice.is_some() || self.fault.is_some() { return false; }
            }
            if let Some(s) = walk.suck {
                self.powers[s as usize].vars[2] = 0;
            }
            // CreatureCmd.Kill(IReadOnlyCollection), CreatureCmd.cs:312-348:
            // finish every death/prevention in the batch before checking defeat.
            // Otherwise an earlier dead ally ends combat before seat 2's Tail.
            self.damage_depth += 1;
            for k in std::mem::take(&mut walk.killed) {
                self.kill_creature(k);
            }
            self.damage_depth -= 1;
            self.check_combat_end();
            if self.is_over {
                break;
            }
            walk.hits -= 1;
            walk.started = false;
            walk.applied = false;
            walk.callbacks.clear();
        }
        let tail = std::mem::replace(&mut walk.tail, MonsterAttackTail::None);
        if !matches!(tail, MonsterAttackTail::None) {
            self.flush_pending_attack();
            match tail {
                MonsterAttackTail::Strength(amount) =>
                    { self.apply_power_to(walk.attacker, PowerId::Strength, amount, Some(walk.attacker)); }
                MonsterAttackTail::WaterfallStomp => {
                    self.monster_power_to_players(walk.attacker, PowerId::Weak, 1);
                    self.apply_power_to(walk.attacker, PowerId::SteamEruption, 3, Some(walk.attacker));
                }
                MonsterAttackTail::None => {}
            }
        }
        true
    }

    // ───────────────────────────── death ─────────────────────────────

    /// `CombatState.kill_creature` (r7 core/combat.py), lifecycle order kept exactly:
    /// before_death -> death prevention -> removal decisions -> after_death/on_ally_death ->
    /// power removal -> creature removal -> ending state.
    pub fn kill_creature(&mut self, c: CId) -> bool {
        self.kill_creature_with_source(c, None)
    }

    pub fn kill_creature_with_source(&mut self, c: CId, source: Option<KRef>) -> bool {
        self.kill_creature_with_force(c, false, source)
    }

    /// C# CreatureCmd.Kill(force: true) skips ShouldDie (Fairy in a Bottle / Lizard Tail),
    /// while still running the normal death hooks and cleanup.
    pub(crate) fn force_kill_creature(&mut self, c: CId) -> bool {
        self.kill_creature_with_force(c, true, None)
    }

    fn kill_creature_with_force(&mut self, c: CId, force: bool, source: Option<KRef>) -> bool {
        // Death listeners issue their own commands.
        self.in_attack_scope(|combat| combat.run_kill_creature(c, force, source))
    }

    fn run_kill_creature(&mut self, c: CId, force: bool, source: Option<KRef>) -> bool {
        let cr = self.cr(c);
        if cr.escaped || (cr.is_dead() && cr.death_processed) {
            return false;
        }
        let current = cr.hp;
        let before = crate::between::PublicState::of(cr);
        {
            let cr = self.cr_mut(c);
            cr.hp = 0;
            // C# CreatureCmd.KillWithoutCheckingWinCondition only loses HP; death does
            // not clear block left by unblockable damage (e.g. Beckon.OnTurnEndInHand).
        }
        if current > 0 {
            self.after_hp_changed(c, -current);
        }
        // C# SwipePower.BeforeDeath runs for every instance, including each player's card.
        for o in self.all_creatures() {
            for p in self.cr(o).power_list() {
                if self.powers[p as usize].meta().death & 1 != 0 {
                    self.power_before_death(p, o, c);
                }
            }
        }
        // LizardTail.cs ShouldDieLate: Hook.ShouldDie checks the dying player's
        // own relics, not only LocalContext/seat zero. Pets remain separate.
        // KillWithoutCheckingWinCondition skips ShouldDie when forced or MaxHp <= 0.
        if !force && self.cr(c).max_hp > 0 && self.players.is_player(c) && self.prevent_player_death(c) {
            self.fire_death_listeners(c, true, source);
            self.fire_relic_after_death(c, source);
            self.fire_card_after_death(true, source);
            self.cr_mut(c).death_processed = false;
            self.check_combat_end();
            return true;
        }
        self.cr_mut(c).death_processed = true;
        self.record_creature_lifecycle(c, "death", before);
        // `isPrimaryEnemy` is read before the dead creature's powers go.
        let primary_enemy = self.cr(c).side == Side::Enemy && !self.is_secondary_enemy(c);
        let (remove, remove_creature) = self.after_death_removals(c);
        // PlayerCombatState.OnPetDied unregisters removable pets, but DieForYou
        // keeps a dead Osty in this roster for the next Summon.
        if remove_creature && let Some(owner) = self.cr(c).pet_owner {
            self.players[owner].pets.retain(|&pet| pet != c);
        }
        self.fire_death_listeners(c, false, source);
        // CreatureCmd.KillWithoutCheckingWinCondition (0.114.0) keeps a creature that dies
        // during its own move or AttackCommand in CombatState with all its powers until
        // that move or command ends (`finish_deferred_death`).
        let deferred = self.death_is_deferred(c);
        if !deferred {
            self.remove_powers_after_death(c, remove);
        }
        // C# removes only enemies from combat (`creature.Side == Enemy`); a dead player stays
        // seated and can still receive powers (`Creature.CanReceivePowers`).
        if remove_creature && !self.players.is_player(c) && !deferred {
            self.remove_dead_creature_from_combat(c);
        }
        // relic fire: core/combat.py:3522 (relic after_death precedes the Queen sync in r7)
        self.fire_relic_after_death(c, source);
        self.fire_card_after_death(false, source);
        // _sync_monster_death_move_responses: Torch Head Amalgam -> Queen.
        if self.cr(c).monster_id == "TORCH_HEAD_AMALGAM" {
            // C# Queen.AfterDeath: only replace a pending BurnBrightForMe with Enrage.
            // Subsequent conditional branches already inspect the living Amalgam.
            let queens: Vec<CId> = self.enemies.iter().copied()
                .filter(|&e| self.cr(e).monster_id == "QUEEN" && self.cr(e).is_alive()).collect();
            for queen in queens {
                if let Some(ai) = self.cr_mut(queen).ai.as_mut() {
                    if ai.state_id(ai.current) == "BURN_BRIGHT_FOR_ME_MOVE" {
                        ai.current = ai.def().states.iter().position(|s| s.id == "ENRAGE_MOVE").unwrap() as u8;
                        ai.next_unset = false;
                    }
                }
            }
        }
        // CreatureCmd.KillWithoutCheckingWinCondition: a primary enemy whose living teammates are
        // all secondary (Minion) takes them down with it (`Kill(teammates)`).
        if primary_enemy {
            let teammates: ArrayVec<CId, 8> = self.alive_enemies();
            if !teammates.is_empty() && teammates.iter().all(|&t| self.is_secondary_enemy(t)) {
                // CreatureCmd.Kill(teammates) runs KillWithoutCheckingWinCondition
                // for the complete snapshot. Otherwise the first minion's death
                // ends combat and marks later living minions escaped before killing.
                self.damage_depth += 1;
                for t in teammates {
                    self.kill_creature_with_source(t, source);
                }
                self.damage_depth -= 1;
            }
        }
        if self.players.is_player(c) {
            self.player_died(c, source);
        }
        self.check_combat_end();
        // CreatureCmd.Kill forces a dead player's readiness after the party-loss check.
        if self.players.is_player(c) && self.cr(c).is_dead() && !self.is_over_or_ending() {
            self.force_end_player_turn(c);
        }
        true
    }

    /// `CombatState.RemoveCreature` for a dead non-player creature.
    fn remove_dead_creature_from_combat(&mut self, c: CId) {
        let before = crate::between::PublicState::of(self.cr(c));
        let cr = self.cr_mut(c);
        cr.escaped = true;
        cr.in_combat = false;
        if let Some(pos) = self.enemies.iter().position(|&e| e == c) {
            self.enemies.remove(pos);
        }
        self.sort_enemies_by_slot();
        if self.cr(c).side == Side::Enemy {
            self.record_creature_lifecycle(c, "remove", before);
        }
    }

    /// The end of `MonsterModel.PerformMove` (0.114.0): `IsPerformingMove = false`, then a
    /// dead monster leaves combat if `Hook.ShouldCreatureBeRemovedFromCombatAfterDeath`
    /// allows it and runs RemoveAllPowersAfterDeath.
    pub(crate) fn end_enemy_move(&mut self, e: CId) {
        let Some(ai) = self.cr_mut(e).ai.as_mut() else { return };
        ai.performing_move = false;
        if !self.cr(e).is_dead() { return; }
        let (remove, remove_creature) = self.after_death_removals(e);
        if remove_creature && !self.cr(e).escaped {
            self.remove_dead_creature_from_combat(e);
        }
        self.remove_powers_after_death(e, remove);
    }

    fn performing_move(&self, c: CId) -> bool {
        self.cr(c).ai.as_ref().is_some_and(|ai| ai.performing_move)
    }

    /// `Creature.IsAttacking`: inside one of its own AttackCommand.Execute calls.
    fn is_attacking(&self, c: CId) -> bool {
        self.attack_stack.iter().any(|a| a.attacking && a.attacker == Some(c))
    }

    /// `Creature.IsAttacking` or `MonsterModel.IsPerformingMove`.
    fn death_is_deferred(&self, c: CId) -> bool {
        self.performing_move(c) || self.is_attacking(c)
    }

    /// The tail of AttackCommand.Execute (0.114.0) for an attacker that was alive when the
    /// command started and is dead now, unless it is performing a move: leave combat if
    /// still an enemy in combat and allowed, RemoveAllPowersAfterDeath on whatever powers it
    /// still has, and Player.DeactivateHooks. It does not check IsAttacking, so an inner
    /// command finishes the death and the outer command's tail runs again.
    fn finish_attack_command_death(&mut self, c: CId) {
        if !self.cr(c).is_dead() || self.performing_move(c) {
            return;
        }
        let (remove, remove_creature) = self.after_death_removals(c);
        if remove_creature && self.cr(c).side == Side::Enemy && self.enemies.contains(&c) {
            self.remove_dead_creature_from_combat(c);
        }
        self.remove_powers_after_death(c, remove);
        if self.players.is_player(c) {
            self.players[c].hooks_active = false;
        }
    }

    fn remove_powers_after_death(&mut self, c: CId, remove: SmallVec<[(PRef, bool); 32]>) {
        for (p, rm) in remove {
            if rm {
                self.remove_power(c, p);
            }
        }
    }

    /// Creature.RemoveAllPowersAfterDeath's per-power decision in application order, and
    /// Hook.ShouldCreatureBeRemovedFromCombatAfterDeath.
    fn after_death_removals(&mut self, c: CId) -> (SmallVec<[(PRef, bool); 32]>, bool) {
        let original = self.cr(c).power_list();
        let mut remove: SmallVec<[(PRef, bool); 32]> = SmallVec::with_capacity(original.len());
        let mut remove_creature = true;
        for &p in &original {
            let meta = self.powers[p as usize].meta();
            let mut keep = false;
            if meta.listens(Hook::ShouldPowerBeRemovedAfterOwnerDeath) {
                keep = !self.power_removed_after_owner_death(p);
            }
            // Creature.cs:574 + Hook.cs:1994-2008 query ALL combat listeners.
            for q in self.all_creatures().into_iter().flat_map(|o| self.cr(o).power_list()).collect::<Vec<_>>() {
                if self.powers[q as usize].meta().listens(Hook::ShouldOtherPowerBeRemovedOnOwnerDeath)
                    && self.power_other_removed_after_owner_death(q, p) == Some(false) {
                    keep = true;
                    break;
                }
            }
            remove.push((p, !keep));
            if meta.listens(Hook::ShouldCreatureBeRemovedFromCombatAfterDeath) {
                remove_creature &= self.power_creature_removed_after_owner_death(p);
            }
        }
        (remove, remove_creature)
    }

    /// The player branch of `CreatureCmd.KillWithoutCheckingWinCondition` plus
    /// `CombatManager.HandlePlayerDeath`: the orb queue empties; while a teammate lives the dead
    /// player's cards leave combat and its energy and stars drop to 0; the team loses once every
    /// player is dead (`CreatureCmd.Kill` -> `LoseCombat`).
    fn player_died(&mut self, p: CId, source: Option<KRef>) {
        // C# CreatureCmd.KillWithoutCheckingWinCondition: a player's living Osty dies too.
        if let Some(o) = self.osty(p).filter(|&o| self.cr(o).is_alive()) {
            self.kill_creature_with_source(o, source);
        }
        let orbs = &mut self.players[p].orbs;
        orbs.orbs.clear();
        orbs.capacity = 0;
        // C# KillWithoutCheckingWinCondition: DeactivateHooks follows Osty's Kill, unless
        // the player is attacking (AttackCommand.Execute deactivates them when it ends).
        if !self.is_attacking(p) {
            self.players[p].hooks_active = false;
        }
        if self.living_players().is_empty() {
            self.is_ending = true;
            return;
        }
        // `HandlePlayerDeath`: while the player's own card play is resolving
        // (`IsExecutingCardOrPotionEffect`), its cards stay until that play ends
        // (`EndCardOrPotionEffect` -> `RemoveDeadPlayerCardsFromCombat`, see resume_pending_play).
        if !self.has_executing_player_effect(p) {
            self.remove_dead_player_cards(p);
        }
        let ps = &mut self.players[p];
        ps.energy = 0;
        ps.stars = 0;
    }

    /// `CombatManager.RemoveDeadPlayerCardsFromCombat`: every pile of the dead player, the play
    /// pile included, leaves combat.
    pub(crate) fn remove_dead_player_cards(&mut self, p: CId) {
        let cards: Vec<_> = self.players[p].hand.iter()
            .chain(self.players[p].draw.iter()).chain(self.players[p].discard.iter())
            .chain(self.players[p].exhaust.iter()).chain(self.players[p].play.iter())
            .map(|&k| (k, self.card_pile(k))).collect();
        let ps = &mut self.players[p];
        ps.hand.clear();
        ps.draw.clear();
        ps.discard.clear();
        ps.exhaust.clear();
        ps.play.clear();
        // CombatManager.RemoveDeadPlayerCardsFromCombat -> CardPileCmd.RemoveFromCombat:
        // remove the complete batch, notify each old pile, then remove from state.
        if !self.living_players().is_empty() {
            for (k, old) in cards {
                self.fire_after_card_changed_piles(k, old, None);
            }
            self.revalidate_removed_player_hand_choice(p);
        }
    }

    /// after_death + on_ally_death for every power instance of every creature (r7 iterates
    /// `iter_power_instances()` per listener and calls both on each power).
    fn fire_death_listeners(&mut self, dead: CId, prevented: bool, source: Option<KRef>) {
        for o in self.all_creatures() {
            for p in self.cr(o).power_list() {
                let death = self.powers[p as usize].meta().death;
                if death & 2 != 0 {
                    self.power_after_death(p, o, dead, prevented, source);
                }
                if death & 4 != 0 {
                    self.power_on_ally_death(p, o, dead, prevented, source);
                }
            }
        }
    }

    /// r7 `power.before_death(owner, creature, combat)`.
    fn power_before_death(&mut self, p: PRef, owner: CId, dead: CId) {
        match self.powers[p as usize].id {
            PowerId::Heist => {
                if dead == owner {
                    // C# HeistPower.BeforeDeath: reward belongs to this instance's Target,
                    // not the whole party. Escape does not invoke this death hook.
                    // Each instance adds its own GoldReward(amount) (RewardsSet.cs:104).
                    if let Some(target) = self.powers[p as usize].target {
                        let amount = self.powers[p as usize].amount.max(0);
                        if target == PLAYER {
                            self.run.extra_gold_reward += amount;
                        } else {
                            self.players[target].extra_gold_reward += amount;
                        }
                        // C# CombatRoom.AddExtraReward appends in listener order.
                        self.end_rewards.push(crate::combat::EndReward::Gold { owner: target, amount });
                    }
                }
            }
            // C# SwipePower.cs:56-63 queues the original DeckVersion, not the
            // combat copy. SpecialCardReward.cs:77-80 adds it only when picked.
            PowerId::Swipe => {
                if dead != owner {
                    return;
                }
                let stored = self.powers[p as usize].vars[0];
                if stored <= 0 {
                    return;
                }
                let Some(target) = self.powers[p as usize].target else { return };
                if let Some(mut card) = self.players[target].stolen_deck_cards
                    .get_mut((stored - 1) as usize).and_then(Option::take)
                {
                    // SwipePower.BeforeDeath registers the DeckVersion for
                    // Target.Player, which may differ from its original owner.
                    card.owner = target;
                    self.end_rewards.push(crate::combat::EndReward::SpecialCard { owner: target, card });
                }
                self.powers[p as usize].vars[0] = 0;
            }
            // powers/monster.py:1370-1376 DoorRevivalPower.before_death.
            PowerId::DoorRevival => {
                if dead == owner {
                    if self.power_private_int(owner, PowerId::DoorRevival, 1) <= 0 {
                        self.set_power_private_int(
                            owner,
                            PowerId::DoorRevival,
                            1,
                            self.cr(owner).max_hp,
                        );
                    }
                    self.set_power_private_int(owner, PowerId::DoorRevival, 0, 1);
                }
            }
            _ => self.unported("power before_death"),
        }
    }

    /// r7 `power.after_death(owner, creature, combat, was_removal_prevented)`.
    fn power_after_death(&mut self, p: PRef, owner: CId, dead: CId, prevented: bool, _source: Option<KRef>) {
        match self.powers[p as usize].id {
            // C# GuardedPower/CoveredPower.AfterDeath: only this applier's protection.
            PowerId::Guarded | PowerId::Covered | PowerId::MagicBomb => {
                if !prevented && self.powers[p as usize].applier == Some(dead) {
                    self.remove_power(owner, p);
                }
            }
            // powers/common.py ShrinkPower.after_death: owner.powers.pop(SHRINK).
            PowerId::Shrink => {
                // ShrinkPower.cs:85: a dead player applier keeps the Shrink.
                if !prevented && self.powers[p as usize].applier == Some(dead) && !self.players.is_player(dead) {
                    self.pop_primary_power(owner, PowerId::Shrink);
                }
            }
            // powers/monster.py SurprisePower.after_death
            PowerId::Surprise => {
                if !prevented && dead == owner && self.powers[p as usize].payload == 0 {
                    self.powers[p as usize].payload = 1;
                    // r7 creates and prepares Fat first, transfers stolen gold, inserts Sneaky,
                    // then inserts the already-prepared Fat.
                    let _ = self.rng.next_int(0, crate::rng::INT_MAX);
                    let (fat, fat_ai) = self.create_monster(MonsterKind::FatGremlin, 0);
                    let fat_id = self.prepare_enemy_in_slot(fat, fat_ai, Some("fat"));
                    // SurprisePower.AfterDeath: one Heist per Thievery instance, same Target.
                    let thefts: ArrayVec<(i32, Option<CId>), 8> = self
                        .cr(owner)
                        .power_list()
                        .iter()
                        .map(|&q| &self.powers[q as usize])
                        .filter(|pw| pw.id == PowerId::Thievery)
                        .map(|pw| (pw.vars[0], pw.target))
                        .collect();
                    for (stolen, target) in thefts {
                        // C# SurprisePower.AfterDeath marks the encounter when
                        // totalStolen > 0, not on an individual Thievery hit.
                        self.gremlin_gold_stolen |= stolen > 0;
                        if stolen > 0
                            && let Some(h) = self.creature_apply_power(fat_id, PowerId::Heist, stolen, None, None, false, true)
                        {
                            self.powers[h as usize].target = target;
                        }
                    }
                    let _ = self.rng.next_int(0, crate::rng::INT_MAX);
                    let (sneaky, sneaky_ai) = self.create_monster(MonsterKind::SneakyGremlin, 0);
                    self.add_enemy_in_slot(sneaky, sneaky_ai, Some("sneaky"));
                    self.insert_prepared_enemy(fat_id);
                }
            }
            PowerId::Dampen => {
                if !prevented && self.dampen_remove_caster(owner, dead) {
                    return;
                }
                if !prevented
                    && self.find_power(owner, PowerId::Dampen) == Some(p)
                    && !self.dampen_remove_caster(owner, dead)
                {
                    self.remove_power(owner, p);
                }
            }
            // powers/turn_effects.py ConstrictPower.after_death.
            PowerId::Constrict => {
                if !prevented && self.powers[p as usize].applier == Some(dead) {
                    self.pop_primary_power(owner, PowerId::Constrict);
                }
            }
            // PossessSpeedPower.cs:57-66 returns each dictionary entry to its
            // actual player, in first-stolen order, without clearing the dictionary.
            PowerId::PossessSpeed => {
                if !prevented && dead == owner {
                    for (_, receiver, stolen) in self.stolen_power_amounts.clone().into_iter().filter(|e| e.0 == p) {
                        self.creature_apply_power(receiver, PowerId::Dexterity, stolen, None, None, false, false);
                    }
                }
            }
            // powers/remaining_c.py ReattachPower.after_death.
            PowerId::Reattach => {
                if prevented || dead != owner {
                    return;
                }
                let has_living_segment = self.enemies.iter().copied().any(|e| {
                    e != owner
                        && self.cr(e).side == self.cr(owner).side
                        && self.cr(e).is_alive()
                        && self.has_power(e, PowerId::Reattach)
                });
                if has_living_segment {
                    self.set_power_private_int(owner, PowerId::Reattach, 0, 1);
                    self.force_enemy_state(owner, "DEAD_MOVE");
                }
            }
            // powers/remaining_a.py AdaptablePower.after_death.
            PowerId::Adaptable => {
                if !prevented && dead == owner {
                    self.set_power_private_int(owner, PowerId::Adaptable, 0, 1);
                    self.force_enemy_state(owner, "RESPAWN_MOVE");
                }
            }
            // powers/monster.py:672-714 IllusionPower.after_death.
            PowerId::Illusion => {
                if prevented || dead != owner {
                    return;
                }
                self.set_power_private_int(owner, PowerId::Illusion, 0, 1);
                let Some(ai) = self.cr(owner).ai.as_ref() else { return };
                // C# IllusionPower.AfterDeath defaults to StateLog.Last().Id;
                // an injected current stun is not part of that log.
                let Some(&follow_up) = ai.log.last() else {
                    self.unported("Illusion requires logged move follow-up");
                    return;
                };
                if !ai.can_transition_away(ai.current) {
                    return; // C# MonsterModel.SetMoveImmediate rejects replacement.
                }
                if let Some(ai) = self.cr_mut(owner).ai.as_mut() {
                    ai.revive_follow_up = follow_up;
                    ai.revive_performed_once = false;
                    ai.current = crate::monster::ILLUSION_REVIVE;
                    ai.next_unset = false;
                }
            }
            // powers/monster.py:822-875 SteamEruptionPower.after_death.
            PowerId::SteamEruption => {
                if prevented || dead != owner || self.cr(owner).monster_id != "WATERFALL_GIANT" {
                    return;
                }
                let cr = self.cr_mut(owner);
                cr.max_hp = 999_999_999;
                cr.hp = 999_999_999;
                cr.hp_display_infinite = true;
                cr.escaped = false;
                cr.death_processed = false;
                self.force_enemy_state(owner, "ABOUT_TO_BLOW_MOVE");
            }
            // powers/remaining_c.py:1048-1069 StockPower.after_death.
            PowerId::Stock => {
                if !prevented && dead == owner {
                    let amount = self.powers[p as usize].amount;
                    if amount > 0 {
                        self.spawn_stock_axebot(amount - 1);
                    }
                }
            }
            // powers/monster.py:1378-1390 DoorRevivalPower.after_death.
            PowerId::DoorRevival => {
                if dead != owner {
                    return;
                }
                if prevented {
                    self.set_power_private_int(owner, PowerId::DoorRevival, 0, 0);
                    return;
                }
                self.spawn_doormaker();
                self.force_enemy_state(owner, "DEAD_MOVE");
            }
            // powers/remaining_b.py:448-458 HexPower.after_death.
            PowerId::Hex => {
                if !prevented && self.powers[p as usize].applier == Some(dead) {
                    self.remove_power(owner, p);
                }
            }
            // powers/monster.py InfestedPower.after_death.
            PowerId::Infested => {
                if !prevented
                    && dead == owner
                    && self.power_private_int(owner, PowerId::Infested, 0) == 0
                {
                    self.set_power_private_int(owner, PowerId::Infested, 0, 1);
                    self.spawn_infested_wrigglers();
                }
            }
            // Models/Powers/ExplosivePower.cs:21-31.
            PowerId::Explosive => {
                if !prevented && dead == owner {
                    let amount = self.powers[p as usize].amount;
                    let targets = self.living_players().to_vec();
                    for target in targets {
                        self.deal_damage(None, target, amount, Props::UNPOWERED);
                    }
                }
            }
            // powers/remaining_b.py PossessStrengthPower.after_death.
            PowerId::PossessStrength => {
                if !prevented && dead == owner {
                    for (_, receiver, stolen) in self.stolen_power_amounts.clone().into_iter().filter(|e| e.0 == p) {
                        self.creature_apply_power(receiver, PowerId::Strength, stolen, None, None, false, false);
                    }
                }
            }
            _ => {
                if !self.fool_power_after_death(p, dead, _source) {
                    self.unported("power after_death");
                }
            }
        }
    }

    /// r7 `power.on_ally_death(owner, dead_creature, combat, was_removal_prevented)`.
    fn power_on_ally_death(&mut self, p: PRef, owner: CId, dead: CId, prevented: bool, _source: Option<KRef>) {
        let same_side = dead != owner && self.cr(dead).side == self.cr(owner).side;
        match self.powers[p as usize].id {
            PowerId::Dampen => {
                if prevented || !self.dampen_remove_caster(owner, dead) {
                    if !prevented && self.find_power(owner, PowerId::Dampen) == Some(p) {
                        self.remove_power(owner, p);
                    }
                }
            }
            // powers/monster.py RavenousPower: Strength + one-turn stun.
            PowerId::Ravenous => {
                if !prevented && same_side && self.cr(owner).is_alive() {
                    let amount = self.powers[p as usize].amount;
                    self.creature_apply_power(owner, PowerId::Strength, amount, None, None, false, false);
                    self.stun_enemy(owner);
                }
            }
            // powers/monster.py CrabRagePower: 6 Strength, 99 unpowered block, then pop itself.
            PowerId::CrabRage => {
                if same_side {
                    self.creature_apply_power(owner, PowerId::Strength, 6, None, None, false, false);
                    let before = self.cr(owner).block;
                    self.gain_recorded_block(owner,99);
                    if self.cr(owner).block > before {
                        self.fire(
                            Hook::AfterBlockGained,
                            Ev::BlockGained {
                                creature: owner,
                                amount: self.cr(owner).block - before,
                            },
                            None,
                        );
                    }
                    self.pop_primary_power(owner, PowerId::CrabRage);
                }
            }
            // powers/monster.py:1222-1238 SurroundedPower.on_ally_death.
            PowerId::Surrounded => {
                if prevented || self.cr(dead).side == self.cr(owner).side {
                    return;
                }
                let hittable = self.hittable_enemies();
                let Some(&first) = hittable.first() else { return };
                let all_left = hittable.iter().all(|&e| self.has_power(e, PowerId::BackAttackLeft));
                let all_right = hittable.iter().all(|&e| self.has_power(e, PowerId::BackAttackRight));
                if all_left || all_right {
                    if all_left {
                        self.set_power_private_int(owner, PowerId::Surrounded, 0, 1);
                    } else {
                        self.set_power_private_int(owner, PowerId::Surrounded, 0, 0);
                    }
                    let _ = first;
                }
            }
            _ => self.unported("power on_ally_death"),
        }
    }

    /// r7 `should_power_be_removed_after_owner_death` overrides.
    fn power_removed_after_owner_death(&mut self, p: PRef) -> bool {
        match self.powers[p as usize].id {
            PowerId::DieForYou
            | PowerId::Minion
            | PowerId::Reattach
            | PowerId::Adaptable
            | PowerId::Illusion
            | PowerId::SteamEruption
            | PowerId::DoorRevival
            | PowerId::WuppysLoyalty => false,
            _ => {
                self.unported("should_power_be_removed_after_owner_death");
                true
            }
        }
    }

    /// r7 `should_other_power_be_removed_on_owner_death`; `None` leaves the target power's
    /// own decision unchanged.
    fn power_other_removed_after_owner_death(&mut self, listener: PRef, target: PRef) -> Option<bool> {
        match self.powers[listener as usize].id {
            // powers/monster.py:742-749. Illusion removes debuffs and preserves non-debuffs.
            PowerId::Illusion => {
                let pw = &self.powers[target as usize];
                // IllusionPower.cs:54-61 preserves ITemporaryPower debuffs too.
                // Type is fixed for Strength even at negative Amount;
                // PowerModel.GetTypeForAmount is NOT used here.
                Some(pw.meta().power_type == PowerType::Debuff && !pw.meta().temporary)
            }
            _ => {
                self.unported("should_other_power_be_removed_on_owner_death");
                None
            }
        }
    }

    fn power_creature_removed_after_owner_death(&mut self, p: PRef) -> bool {
        match self.powers[p as usize].id {
            PowerId::DieForYou
            | PowerId::Reattach
            | PowerId::Adaptable
            | PowerId::Illusion
            | PowerId::SteamEruption
            // WuppysLoyaltyPower.cs:53-60: false only for its own (dying) owner.
            | PowerId::DoorRevival
            | PowerId::WuppysLoyalty => false,
            _ => {
                self.unported("should_creature_be_removed_from_combat_after_death");
                true
            }
        }
    }

    fn force_enemy_state(&mut self, owner: CId, state: &str) {
        let Some(ai) = self.cr(owner).ai.as_ref() else { return };
        let index = crate::content::state_index(ai.def(), state);
        if let Some(ai) = self.cr_mut(owner).ai.as_mut() {
            ai.current = index;
            ai.next_unset = false;
        }
    }

    /// powers/monster.py:716-722 IllusionPower.revive.
    pub(crate) fn power_illusion_revive(&mut self, owner: CId) {
        if self.power_private_int(owner, PowerId::Illusion, 0) == 0 {
            return;
        }
        self.set_power_private_int(owner, PowerId::Illusion, 0, 0);
        let max_hp = self.cr(owner).max_hp;
        let cr = self.cr_mut(owner);
        cr.hp = max_hp;
        cr.escaped = false;
        cr.death_processed = false;
    }

    /// `CombatState.should_owner_death_trigger_fatal` for currently ported overrides.
    pub(crate) fn should_owner_death_trigger_fatal(&mut self, target: CId) -> bool {
        let powers = self.cr(target).powers.clone();
        for p in powers {
            if !self.powers[p as usize].meta().listens(Hook::ShouldOwnerDeathTriggerFatal) {
                continue;
            }
            match self.powers[p as usize].id {
                PowerId::Minion => return false,
                PowerId::Reattach => {
                    let other_living_segment = self.enemies.iter().copied().any(|e| {
                        e != target
                            && self.cr(e).side == self.cr(target).side
                            && self.cr(e).is_alive()
                            && self.has_power(e, PowerId::Reattach)
                    });
                    if other_living_segment {
                        return false;
                    }
                }
                _ => {
                    self.unported("should_owner_death_trigger_fatal");
                    return false;
                }
            }
        }
        true
    }

    /// `owner.powers.pop(power_id, None)`: drops the primary dict entry without on_removed
    /// (extra instances stay where they are).
    fn pop_primary_power(&mut self, owner: CId, id: PowerId) {
        let cr = &mut self.creatures[owner as usize];
        if let Some(pos) = cr.powers.iter().position(|&q| self.powers[q as usize].id == id) {
            cr.powers.remove(pos);
        }
    }

    /// `CombatState.stun_enemy(creature)`: the next move becomes a one-turn stun that then
    /// continues with the move that was selected.
    pub fn stun_enemy(&mut self, e: CId) -> bool {
        self.stun_enemy_with_move(e, crate::monster::StunMove::Nothing, None)
    }

    /// C# Creature.StunInternal -> MonsterModel.SetMoveImmediate: an unperformed
    /// must-perform move rejects replacement, preserving both its body and follow-up.
    pub(crate) fn stun_enemy_with_move(
        &mut self, e: CId, body: crate::monster::StunMove, follow_up: Option<u8>,
    ) -> bool {
        let cr = &mut self.creatures[e as usize];
        if cr.is_player || cr.is_dead() {
            return false;
        }
        let Some(ai) = cr.ai.as_mut() else { return false };
        if !ai.can_transition_away(ai.current) {
            return true;
        }
        // C# Creature.StunInternal defaults to StateLog.Last(). The interrupted
        // rolled move is already there; an injected/performed stun is never there.
        if let Some(next) = follow_up {
            ai.stun_follow_up = next;
        } else if let Some(&last) = ai.log.last() {
            ai.stun_follow_up = last;
        }
        ai.performed_once &= !(1u64 << 63);
        ai.stun_move = body;
        ai.current = crate::monster::STUNNED;
        // C# SetMoveImmediate/ForceCurrentState do not perform a move.
        true
    }

    /// `_prevent_death_if_needed` for the player: Fairy in a Bottle first, then relic
    /// `should_die_late` (Lizard Tail), in r7 order.
    fn prevent_player_death(&mut self, owner: CId) -> bool {
        // FairyInABottle.cs:27 ShouldDie checks Owner.Creature. Its
        // AfterPreventingDeath calls OnUseWrapper, consuming that owner's slot
        // before OnUse heals that same creature; Fairy precedes ShouldDieLate.
        let Some(slots) = self.potion_slots_for_player(owner) else {
            self.unported("death prevention requires owner potion inventory");
            return false;
        };
        if let Some(slot) = slots.iter().position(|p| *p == Some(PotionId::Fairyinabottle)) {
            if owner == PLAYER { self.run.potions[slot] = None; }
            else { self.players[owner].potions.as_mut().unwrap()[slot] = None; }
            self.fire(Hook::BeforePotionUsed, Ev::None, None);
            self.potion_effect_for_player(owner, PotionId::Fairyinabottle, Some(owner));
            self.fire_relic_after_potion_used(owner, PotionId::Fairyinabottle, Some(owner));
            return true;
        }
        for r in 0..self.run.relics.len() {
            if self.relic_should_prevent_player_death(r, owner) {
                return true;
            }
        }
        false
    }

    pub fn sort_enemies_by_slot(&mut self) {
        if self.encounter_slots.is_empty() {
            return;
        }
        let slots = self.encounter_slots;
        let creatures = &self.creatures;
        let mut v: Vec<CId> = self.enemies.iter().copied().collect();
        v.sort_by_key(|&e| creatures[e as usize].slot.and_then(|s| slots.iter().position(|x| *x == s)).unwrap_or(slots.len()));
        self.enemies.clear();
        self.enemies.extend(v);
    }

    // ───────────────────────────── combat end ─────────────────────────────

    /// `_check_combat_end`.
    pub fn check_combat_end(&mut self) {
        if self.damage_depth > 0 {
            return;
        }
        // r7 _check_combat_end uses the same live victory predicate as
        // CombatManager.IsEnding, including powers that keep a dead owner's
        // combat alive while a revive is pending.
        let victory_ready = self.is_combat_ending_live();
        let loss_ready = self.living_players().is_empty();
        self.is_ending = victory_ready || loss_ready;
        if self.is_ending && (self.in_play_phase || self.end_defer_depth > 0
            || self.pending_turn_end_hooks.is_some() || self.turn_end_join.is_some()
            || self.has_parked_turn_end_tasks()) {
            return;
        }
        // CombatManager.CheckWinCondition drains PendingLoss before victory.
        // A lethal Thorns counterhit can leave both sides dead in one command.
        if loss_ready {
            self.end_combat(false);
        } else if victory_ready {
            for e in self.alive_enemies() {
                self.cr_mut(e).escaped = true;
            }
            self.end_combat(true);
        }
    }

    fn end_combat(&mut self, won: bool) {
        if self.is_over {
            return;
        }
        self.is_over = true;
        self.won = won;
        if won && self.side == Side::Player {
            self.enemy_turn_start = Some((self.run.total_floor, self.round, 0));
        }
        crate::between::stage("combat_end",None);
        self.pending_exhaust_walks.clear();
        for (_, walk) in std::mem::take(&mut self.pending_damage_walks) {
            self.cancel_damage_received_walk(walk);
        }
        self.pending_puzzle_draws.clear();
        self.pending_monster_attacks.clear();
        if self.run.choice_scheduling.is_live() {
            // CombatManager.CheckWinCondition cancels queued/paused hook actions.
            self.cancel_live_orb_walks();
            self.pending_choice = None;
            self.pending_choice_orb_context = None;
            let spans = std::mem::take(&mut self.pending_choice_orb_spans);
            self.finish_orb_context(&spans, "cancel");
            self.choice_options.clear();
            self.choice_selected.clear();
            self.pending_player_turn_hooks = None;
            self.pending_live_setup = None;
            self.pending_turn_setup = None;
            self.deferred_setup_choices.clear();
            self.signalled_setup_choice = None;
        }
        if !won {
            self.record_combat_result();
            return;
        }
        // `Player.ReviveBeforeCombatEnd`: a dead teammate comes back with 1 hp (`CreatureCmd.Heal`).
        for p in 0..self.players.len() as CId {
            let before=crate::between::PublicState::of(self.cr(p));
            let cr = self.cr_mut(p);
            if cr.is_dead() {
                cr.hp = 1;
                cr.death_processed = false;
                // Creature.HealInternal -> Player.ActivateHooks, before AfterCombatEnd.
                self.players[p].hooks_active = true;
                self.record_public_heal(p,"revive",before,1);
            }
        }
        self.fire(Hook::AfterCombatEnd, Ev::None, None);
        // fire: run/run_manager.py:1943-1949
        self.fire_card_after_combat_end();
        // _clear_combat_end_state: every player's block/powers and piles.
        for owner in 0..self.players.len() as CId {
            let player = self.cr_mut(owner);
            player.block = 0;
            player.powers.clear();
            player.extra.clear();
            let p = &mut self.players[owner];
            p.hand.clear();
            p.draw.clear();
            p.discard.clear();
            p.exhaust.clear();
            p.play.clear();
            // PlayerCombatState.AfterCombatEnd clears _pets, not the allies' powers.
            p.pets.clear();
        }
        self.fire_after_combat_victory();
        self.record_combat_result();
        let _ = Side::Player;
    }
}
