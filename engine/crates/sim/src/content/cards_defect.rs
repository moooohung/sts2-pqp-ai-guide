//! Every Defect card (r7 `cards/defect.py`, 91 effects), on the shared `kit` helpers and the
//! C#-shaped orb queue (`crate::orbs`). Prism, Kaleidoscope and similar relics put these into
//! Ironclad runs.

use super::kit::*;
use crate::card::{CId, KRef};
use crate::choice::{ChoiceSrc, Resolver};
use crate::combat::{Combat, PileKind, PilePos, Props};
use crate::orbs::OrbKind;
use crate::tables::*;
use arrayvec::ArrayVec;

fn resolver(id: CardId, k: KRef) -> Resolver {
    Resolver { src: ChoiceSrc::Card(id), k, target: None, step: 0, arg: 0 }
}

/// `card.energy_spent` (+1 when upgraded) for the X-cost orb cards.
fn x_plus_upgrade(c: &Combat, k: KRef) -> i32 {
    let card = &c.cards[k as usize];
    card.energy_spent + i32::from(card.upgraded)
}

/// Evoke the front orb `n` times; only the last evoke removes it (`OrbCmd.EvokeNext(dequeue)`).
fn evoke_front_times(c: &mut Combat, who: CId, n: i32) {
    for i in 0..n.max(0) {
        if c.players[who].orbs.orbs.is_empty() {
            break;
        }
        if i == n - 1 {
            c.evoke_front_orb(who);
        } else {
            c.evoke_front_orb_keep(who);
        }
    }
}

/// Returns `false` for cards this group does not own.
pub(crate) fn play(c: &mut Combat, k: KRef, t: Option<CId>) -> bool {
    let id = c.cards[k as usize].id;
    let who = owner(c, k);
    match id {
        // C# Fuel.OnPlay: token energy, with the upgraded amount from its dynamic var.
        CardId::Fuel => gain_energy(c, who, var(c, k, VarKey::Energy, 1)),
        // ── BASIC ──
        CardId::StrikeDefect | CardId::Leap | CardId::BootSequence | CardId::DefendDefect => {
            if c.cards[k as usize].damage.is_some() {
                hit(c, k, target(t));
            } else {
                block(c, k);
            }
        }
        CardId::Zap => c.channel_orb(who, OrbKind::Lightning),
        CardId::Dualcast => evoke_front_times(c, who,2),
        // ── COMMON ──
        CardId::BallLightning => {
            hit(c, k, target(t));
            c.after_card_attack(k, t, |c, k, _, _| {
                let who = c.cards[k as usize].owner;
                c.channel_orb(who, OrbKind::Lightning);
            });
        }
        CardId::Barrage => {
            let n = c.players[who].orbs.orbs.len() as i32;
            hit_n(c, k, target(t), n);
        }
        CardId::BeamCell => {
            let t = target(t);
            hit(c, k, t);
            c.after_card_attack(k, t, |c, k, t, _| {
                let t = target(t);
                let v = var(c, k, VarKey::Vulnerable, 1);
                c.apply_power_to(t, PowerId::Vulnerable, v, None);
            });
        }
        CardId::BoostAway => {
            block(c, k);
            status_to_discard(c, who, CardId::Dazed);
        }
        CardId::ChargeBattery => {
            block(c, k);
            let e = var(c, k, VarKey::Energy, 1);
            self_power(c, k, PowerId::EnergyNextTurn, e);
        }
        CardId::Claw => {
            hit(c, k, target(t));
            let inc = var(c, k, VarKey::Increase, 2);
            for q in c.pile_cards(who) {
                if c.cards[q as usize].id == CardId::Claw && c.cards[q as usize].owner == who {
                    increase_damage(c, q, inc);
                }
            }
        }
        CardId::ColdSnap => {
            hit(c, k, target(t));
            c.after_card_attack(k, t, |c, k, _, _| {
                let who = c.cards[k as usize].owner;
                c.channel_orb(who, OrbKind::Frost);
            });
        }
        // C# Rebound.OnPlay: finish damage before applying the owner's pile modifier.
        CardId::Rebound => {
            hit(c, k, target(t));
            c.after_card_attack(k, t, |c, k, _, _| {
                self_power(c, k, PowerId::Rebound, 1);
            });
        }
        CardId::CompileDriver => {
            hit(c, k, target(t));
            c.after_card_attack(k, t, |c, k, _, _| {
                let who = c.cards[k as usize].owner;
                let n = c.count_distinct_orb_kinds(who);
                if n > 0 {
                    draw(c, k, n);
                }
            });
        }
        CardId::Coolheaded => {
            c.channel_orb(who, OrbKind::Frost);
            let n = var(c, k, VarKey::Cards, 1);
            draw(c, k, n);
        }
        CardId::FocusedStrikeCard => {
            hit(c, k, target(t));
            c.after_card_attack(k, t, |c, k, _, _| {
                let n = var(c, k, VarKey::FocusPower, 1);
                self_power(c, k, PowerId::FocusedStrike, n);
            });
        }
        CardId::GoForTheEyes => {
            let t = target(t);
            hit(c, k, t);
            c.after_card_attack(k, t, |c, k, t, _| {
                let t = target(t);
                if intends_to_attack(c, t) {
                    let n = var(c, k, VarKey::Weak, 1);
                    c.apply_power_to(t, PowerId::Weak, n, None);
                }
            });
        }
        CardId::GunkUp => {
            let n = var(c, k, VarKey::HitCount, 3);
            hit_n(c, k, target(t), n);
            c.after_card_attack(k, t, |c, k, _, _| {
                let who = c.cards[k as usize].owner;
                status_to_discard(c, who, CardId::Slimed);
            });
        }
        CardId::Hologram => {
            block(c, k);
            if !c.players[who].discard.is_empty() {
                let cards: Vec<KRef> = c.players[who].discard.clone();
                c.request_card_choice(&cards, PileKind::Discard, resolver(id, k), false);
            }
        }
        CardId::Hotfix => {
            let n = var(c, k, VarKey::FocusPower, 2);
            self_power(c, k, PowerId::Hotfix, n);
        }
        CardId::LightningRod => {
            block(c, k);
            let n = var(c, k, VarKey::LightningRodPower, 2);
            self_power(c, k, PowerId::LightningRod, n);
        }
        CardId::MomentumStrike => {
            hit(c, k, target(t));
            c.cards[k as usize].set_energy_cost(0, crate::card::CostExpiry::Combat, false);
        }
        CardId::SweepingBeam => {
            hit_all(c, k);
            c.after_card_attack(k, t, |c, k, _, _| {
                let n = var(c, k, VarKey::Cards, 1);
                draw(c, k, n);
            });
        }
        CardId::Turbo => {
            let n = var(c, k, VarKey::Energy, 2);
            gain_energy(c, who, n);
            status_to_discard(c, who, CardId::Void);
        }
        CardId::Uproar => {
            hit_n(c, k, target(t), var(c, k, VarKey::HitCount, 2));
            c.after_card_attack(k, t, |c, k, _, _| {
                let who = c.cards[k as usize].owner;
                let attacks = |c: &Combat, playable_only: bool| -> Vec<KRef> {
                    c.players[who].draw.iter().copied().filter(|&q| {
                        let card = &c.cards[q as usize];
                        card.card_type == CardType::Attack && (!playable_only || !card.is_unplayable())
                    }).collect()
                };
                // Uproar.cs:34-39: the playable list is shuffled even when empty (0.113.0
                // UnstableShuffle draws its child seed first), then the fallback list.
                let mut cands = attacks(c, true);
                stable_shuffle(c, &mut cands);
                if cands.is_empty() {
                    cands = attacks(c, false);
                    stable_shuffle(c, &mut cands);
                }
                if let Some(&card) = cands.first() {
                    c.auto_play_card(card, None, false);
                }
            });
        }
        // ── UNCOMMON ──
        CardId::BulkUp => {
            let s = var(c, k, VarKey::Strength, 2);
            let d = var(c, k, VarKey::Dexterity, 2);
            self_power(c, k, PowerId::Strength, s);
            self_power(c, k, PowerId::Dexterity, d);
            let n = var(c, k, VarKey::OrbSlots, 1);
            c.remove_orb_slots(who, n);
        }
        CardId::Capacitor => {
            let n = var(c, k, VarKey::Repeat, 2);
            c.add_orb_slots(who, n);
        }
        CardId::Chaos => {
            for _ in 0..var(c, k, VarKey::Repeat, 1).max(0) {
                c.channel_random_orb(who);
            }
        }
        CardId::Chill => {
            for _ in c.hittable_enemies() {
                c.channel_orb(who, OrbKind::Frost);
            }
        }
        CardId::DarknessCard => {
            c.channel_orb(who, OrbKind::Dark);
            let n = var(c, k, VarKey::Passives, if c.cards[k as usize].upgraded { 2 } else { 1 });
            for i in 0..c.players[who].orbs.orbs.len() {
                if c.players[who].orbs.orbs[i].kind == OrbKind::Dark {
                    for _ in 0..n {
                        c.orb_passive_once(who, i);
                    }
                }
            }
        }
        CardId::DoubleEnergy => c.players[who].energy*= 2,
        CardId::EnergySurge => {
            // C# EnergySurge.OnPlay: GetTeammatesOf includes the owner.
            let n = var(c, k, VarKey::Energy, 2);
            for player in 0..c.players.len() as CId {
                if c.cr(player).is_alive() {
                    gain_energy(c, player, n);
                }
            }
        }
        CardId::Feral => {
            let n = var(c, k, VarKey::FeralPower, 1);
            self_power(c, k, PowerId::Feral, n);
        }
        CardId::FightThrough => {
            block(c, k);
            for _ in 0..var(c, k, VarKey::Wounds, 2) {
                status_to_discard(c, who, CardId::Wound);
            }
        }
        CardId::Ftl => {
            hit(c, k, target(t));
            c.after_card_attack(k, t, |c, k, _, _| {
                let who = c.cards[k as usize].owner;
                let max = var(c, k, VarKey::PlayMax, if c.cards[k as usize].upgraded { 4 } else { 3 });
                if plays_finished(c, who) < max {
                    let n = var(c, k, VarKey::Cards, 1);
                    draw(c, k, n);
                }
            });
        }
        CardId::Fusion => c.channel_orb(who, OrbKind::Plasma),
        CardId::Glacier => {
            block(c, k);
            c.channel_orb(who, OrbKind::Frost);
            c.channel_orb(who, OrbKind::Frost);
        }
        CardId::Glasswork => {
            block(c, k);
            c.channel_orb(who, OrbKind::Glass);
        }
        CardId::Hailstorm => {
            let n = var(c, k, VarKey::HailstormPower, 6);
            self_power(c, k, PowerId::Hailstorm, n);
        }
        CardId::IterationCard => {
            let n = var(c, k, VarKey::IterationPower, 2);
            self_power(c, k, PowerId::Iteration, n);
        }
        CardId::LoopCard => {
            let n = var(c, k, VarKey::Loop, 1);
            self_power(c, k, PowerId::Loop, n);
        }
        CardId::NullCard => {
            let t = target(t);
            hit(c, k, t);
            c.after_card_attack(k, t, |c, k, t, _| {
                let who = c.cards[k as usize].owner;
                let t = target(t);
                let n = var(c, k, VarKey::Weak, 2);
                c.apply_power_to(t, PowerId::Weak, n, None);
                c.channel_orb(who, OrbKind::Dark);
            });
        }
        // Overclock.cs: the Burn is added after the awaited Draw.
        CardId::Overclock => {
            let n = var(c, k, VarKey::Cards, 2);
            c.draw_then(k, n, None, |c, k, _, _| {
                let who = c.cards[k as usize].owner;
                status_to_discard(c, who, CardId::Burn);
            });
        }
        CardId::Refract => {
            let n = var(c, k, VarKey::HitCount, 2);
            hit_n(c, k, target(t), n);
            c.after_card_attack(k, t, |c, k, _, _| {
                let who = c.cards[k as usize].owner;
                let n = var(c, k, VarKey::Repeat, 2);
                for _ in 0..n {
                    c.channel_orb(who, OrbKind::Glass);
                }
            });
        }
        CardId::RocketPunch => {
            hit(c, k, target(t));
            c.after_card_attack(k, t, |c, k, _, _| {
                let who = c.cards[k as usize].owner;
                let n = var(c, k, VarKey::Cards, 1);
                c.draw_cards_at_end_of_play(who, n);
            });
        }
        CardId::Scavenge => {
            let e = var(c, k, VarKey::Energy, 2);
            if c.players[who].hand.is_empty() {
                self_power(c, k, PowerId::EnergyNextTurn, e);
            } else {
                let hand: ArrayVec<KRef, { crate::combat::MAX_HAND_SIZE }> = c.players[who].hand.iter().copied().collect();
                c.request_card_choice(&hand, PileKind::Hand, resolver(id, k), false);
            }
        }
        CardId::Scrape => {
            hit(c, k, target(t));
            c.after_card_attack(k, t, |c, k, _, _| {
                let who = c.cards[k as usize].owner;
                if c.is_over {
                    return;
                }
                let n = var(c, k, VarKey::Cards, 4);
                c.draw_cards_then_discard_nonzero(who,n);
            });
        }
        CardId::ShadowShield => {
            block(c, k);
            c.channel_orb(who, OrbKind::Dark);
        }
        CardId::Skim => {
            let n = var(c, k, VarKey::Cards, 3);
            // Skim.OnPlay ends with awaited Draw; PendingPlay owns its continuation.
            c.draw_cards_at_end_of_play(who, n);
        }
        CardId::Smokestack => {
            let n = var(c, k, VarKey::SmokestackPower, 5);
            self_power(c, k, PowerId::Smokestack, n);
        }
        CardId::StormCard => {
            let n = var(c, k, VarKey::StormPower, 1);
            self_power(c, k, PowerId::Storm, n);
        }
        CardId::Subroutine => self_power(c, k, PowerId::Subroutine, 1),
        CardId::Sunder => {
            let t = target(t);
            hit(c, k, t);
            // Sunder.cs:35: the command's own WasTargetKilled.
            c.after_card_attack(k, Some(t), |c, k, _, a| {
                if a.any_target_killed() {
                    let n = var(c, k, VarKey::Energy, 3);
                    gain_energy(c, owner(c, k), n);
                }
            });
        }
        CardId::Synchronize => {
            let n = c.count_distinct_orb_kinds(who) * var(c, k, VarKey::CalcExtra, 2);
            if n > 0 {
                self_power(c, k, PowerId::Synchronize, n);
            }
        }
        CardId::Synthesis => {
            hit(c, k, target(t));
            c.after_card_attack(k, t, |c, k, _, _| {
                self_power(c, k, PowerId::FreePower, 1);
            });
        }
        CardId::Tempest => {
            for _ in 0..x_plus_upgrade(c, k).max(0) {
                c.channel_orb(who, OrbKind::Lightning);
            }
        }
        CardId::TeslaCoil => {
            let t = target(t);
            hit(c, k, t);
            // AttackCommand.Execute (including AfterAttack) completes before
            // the following OrbCmd.Passive calls.
            c.after_card_attack(k, t, |c, k, t, _| {
                let who = c.cards[k as usize].owner;
                let t = target(t);
                let orbs = c.players[who].orbs.orbs.clone();
                for orb in orbs {
                    if orb.kind == OrbKind::Lightning {
                        // TeslaCoil.OnPlay awaits Passive twice per Lightning orb
                        // when upgraded, with the explicit card target.
                        for _ in 0..if c.cards[k as usize].upgraded {2}else{1} {
                            let v = c.orb_passive_value(who, orb);
                            let activation = c.record_orb_activation(who, orb, "passive", false);
                            activation.target(t);
                            if v > 0 {
                                c.apply_damage(t, v, Props::UNPOWERED, Some(who));
                            }
                        }
                    }
                }
            });
        }
        CardId::ThunderCard => {
            let n = var(c, k, VarKey::ThunderPower, 6);
            self_power(c, k, PowerId::Thunder, n);
        }
        CardId::WhiteNoise => {
            // create_character_cards defaults to distinct=True (cards/factory.py).
            if let Some(&g) = c.generate_character_cards(who,Some(CardType::Power), None, 1, true).first() {
                c.set_temporary_free_this_turn(g);
                c.add_generated_card(g, PileKind::Hand, PilePos::Bottom, true);
            }
        }
        // ── RARE ──
        CardId::AdaptiveStrike => {
            hit(c, k, target(t));
            c.after_card_attack(k, t, |c, k, _, _| {
                let mut clone = c.create_clone(k);
                clone.set_energy_cost(0, crate::card::CostExpiry::Combat, false);
                let g = c.cards.len() as KRef;
                c.card_hook_mask |= CARD_HOOKS[clone.id.index()];
                c.cards.push(clone);
                c.add_generated_card(g, PileKind::Discard, PilePos::Bottom, true);
            });
        }
        CardId::AllForOne => {
            hit(c, k, target(t));
            c.after_card_attack(k, t, |c, k, _, _| {
                let who = c.cards[k as usize].owner;
                let discard: Vec<KRef> = c.players[who].discard.clone();
                for q in discard {
                    let card = &c.cards[q as usize];
                    if !matches!(card.card_type, CardType::Attack | CardType::Skill | CardType::Power) || card.x_cost {
                        continue;
                    }
                    if c.modified_card_cost(who, q) == 0 {
                        move_to_hand(c, q);
                    }
                }
            });
        }
        CardId::BufferCard => {
            let n = var(c, k, VarKey::BufferPower, 1);
            self_power(c, k, PowerId::Buffer, n);
        }
        CardId::ConsumingShadow => {
            for _ in 0..var(c, k, VarKey::Repeat, 2) {
                c.channel_orb(who, OrbKind::Dark);
            }
            let n = var(c, k, VarKey::ConsumingShadowPower, 1);
            self_power(c, k, PowerId::ConsumingShadow, n);
        }
        CardId::Coolant => {
            let n = var(c, k, VarKey::CoolantPower, 2);
            self_power(c, k, PowerId::Coolant, n);
        }
        CardId::CreativeAiCard => {
            let n = var(c, k, VarKey::CreativeAi, 1);
            self_power(c, k, PowerId::CreativeAi, n);
        }
        // HelloWorld.cs:19-23 applies one HelloWorldPower. The upgrade only
        // adds Innate, so the played effect stays at one stack.
        CardId::HelloWorldCard => self_power(c, k, PowerId::HelloWorld, 1),
        CardId::Defragment => {
            let n = var(c, k, VarKey::FocusPower, 1);
            self_power(c, k, PowerId::Focus, n);
        }
        CardId::EchoFormCard => {
            let n = var(c, k, VarKey::EchoForm, 1);
            self_power(c, k, PowerId::EchoForm, n);
        }
        CardId::FlakCannon => {
            let statuses: Vec<KRef> = c.pile_cards(who).into_iter()
                .filter(|&q| !c.players[who].exhaust.contains(&q) && c.cards[q as usize].is_status()).collect();
            for &q in &statuses {
                exhaust(c, q);
            }
            for _ in 0..c.attack_hit_count(k, statuses.len() as i32) {
                if c.cr(who).is_dead() {
                    break;
                }
                let alive = c.hittable_enemies();
                if alive.is_empty() {
                    break;
                }
                let e = alive[c.run.rngs.combat_targets.choice_index(alive.len())];
                hit(c, k, e);
            }
        }
        CardId::GeneticAlgorithm => {
            let base = var(c, k, VarKey::Block, 0);
            block_base(c, k, base);
            let inc = var(c, k, VarKey::Increase, 3);
            increase_block(c, k, inc);
            // GeneticAlgorithm.OnPlay also calls BuffFromPlay on its DeckVersion, so the growth
            // carries into later combats (gate seed 33634286198667).
            let (deck, who) = (c.cards[k as usize].deck_version, c.cards[k as usize].deck_owner);
            if let Some(original) = deck.and_then(|i| c.player_deck_mut(who).get_mut(i as usize))
                .filter(|original| original.id == CardId::GeneticAlgorithm)
            {
                original.cv.genetic_algorithm_growth += inc;
                original.block = Some(original.block.unwrap_or(0) + inc);
                if let Some(v) = original.vars.iter_mut().find(|(key, _)| *key == VarKey::Block) { v.1 += inc; }
            } else if deck.is_some() {
                c.unported("Genetic Algorithm missing deck version");
            }
        }
        CardId::HelixDrill => {
            // HelixDrill.cs (0.113.0): energy spent this turn minus the unfinished
            // current play's own EnergySpent, not its present cost.
            let mut hits = c.hist.energy_spent_this_turn[who as usize];
            if c.pending_play.iter().any(|play| play.card == k) {
                hits -= c.cards[k as usize].energy_spent;
            }
            hit_n(c, k, target(t), hits);
        }
        CardId::Hyperbeam => {
            hit_all(c, k);
            c.after_card_attack(k, t, |c, k, _, _| {
                let n = var(c, k, VarKey::FocusPower, 3);
                self_power(c, k, PowerId::HyperbeamFocusDown, n);
            });
        }
        CardId::IceLance => {
            hit(c, k, target(t));
            c.after_card_attack(k, t, |c, k, _, _| {
                let who = c.cards[k as usize].owner;
                for _ in 0..var(c, k, VarKey::Repeat, 3) {
                    c.channel_orb(who, OrbKind::Frost);
                }
            });
        }
        // C# Ignition.OnPlay channels Plasma for cardPlay.Target.Player.
        CardId::Ignition => c.channel_orb(t.expect("IGNITION without target"), OrbKind::Plasma),
        CardId::MachineLearningCard => {
            let n = var(c, k, VarKey::Cards, 1);
            self_power(c, k, PowerId::MachineLearning, n);
        }
        CardId::MeteorStrike => {
            hit(c, k, target(t));
            c.after_card_attack(k, t, |c, k, _, _| {
                let who = c.cards[k as usize].owner;
                for _ in 0..3 {
                    c.channel_orb(who, OrbKind::Plasma);
                }
            });
        }
        CardId::Modded => {
            let slots = var(c, k, VarKey::Repeat, 1);
            c.add_orb_slots(who, slots);
            let n = var(c, k, VarKey::Cards, 1);
            c.draw_cards_then_increase_combat_cost(who, n, k);
        }
        CardId::MultiCast => {
            let n = x_plus_upgrade(c, k);
            evoke_front_times(c, who,n);
        }
        CardId::Rainbow => {
            c.channel_orb(who, OrbKind::Lightning);
            c.channel_orb(who, OrbKind::Frost);
            c.channel_orb(who, OrbKind::Dark);
        }
        CardId::Reboot => {
            let hand: Vec<KRef> = c.players[who].hand.drain(..).collect();
            c.players[who].draw.extend(hand.iter().copied());
            for q in hand { c.fire_after_card_changed_piles(q, PileKind::Hand, None); }
            let n = var(c, k, VarKey::Cards, 4);
            c.shuffle_then_draw(who,n);
        }
        // C# Shatter.OnPlay: for each orb held after the hit, EvokeNext(dequeue: false) then
        // EvokeNext() - every orb is evoked twice.
        CardId::Shatter => {
            hit_all(c, k);
            c.after_card_attack(k, t, |c, k, _, _| {
                let who = c.cards[k as usize].owner;
                for _ in 0..c.players[who].orbs.orbs.len() {
                    evoke_front_times(c, who,2);
                }
            });
        }
        CardId::SignalBoost => {
            let n = var(c, k, VarKey::SignalBoostPower, 1);
            self_power(c, k, PowerId::SignalBoost, n);
        }
        CardId::SpinnerCard => {
            if c.cards[k as usize].upgraded {
                c.channel_orb(who, OrbKind::Glass);
            }
            let n = var(c, k, VarKey::SpinnerPower, 1);
            self_power(c, k, PowerId::Spinner, n);
        }
        CardId::Supercritical => {
            let n = var(c, k, VarKey::Energy, 4);
            gain_energy(c, who, n);
        }
        CardId::TrashToTreasure => self_power(c, k, PowerId::TrashToTreasure, 1),
        CardId::Voltaic => {
            for _ in 0..c.hist.public_lightning_channels[usize::from(who)] {
                c.channel_orb(who, OrbKind::Lightning);
            }
        }
        CardId::Hibernate => {
            c.apply_power_to(who, PowerId::Hibernate, 1, Some(who));
            for _ in 0..var(c, k, VarKey::Repeat, 2).max(0) {
                c.channel_orb(who, OrbKind::Frost);
            }
        }
        CardId::OneForAll => {
            // C# OneForAll.OnPlay applies the power to CombatState.Players in seat order.
            let n = var(c, k, VarKey::OneForAllPower, 3);
            for player in 0..c.players.len() as CId {
                c.apply_power_to(player, PowerId::OneForAll, n, Some(who));
            }
        }
        // ── ANCIENT ──
        CardId::BiasedCognitionCard => {
            let f = var(c, k, VarKey::FocusPower, 4);
            let b = var(c, k, VarKey::BiasedCognitionPower, 1);
            self_power(c, k, PowerId::Focus, f);
            self_power(c, k, PowerId::BiasedCognition, b);
        }
        CardId::Quadcast => {
            let n = var(c, k, VarKey::Repeat, 4);
            evoke_front_times(c, who,n);
        }
        CardId::Compact => {
            block(c, k);
            let up = c.cards[k as usize].upgraded;
            let statuses: ArrayVec<KRef, { crate::combat::MAX_HAND_SIZE }> =
                c.players[who].hand.iter().copied().filter(|&q| c.cards[q as usize].is_status()).collect();
            transform_cards_in_pile(c, &statuses, CardId::Fuel, up);
        }
        CardId::ImitationLearning => {
            // C# ImitationLearning.OnPlay: instances are keyed by PlayerTarget.
            let Some(player) = t else {
                c.unported("ImitationLearning requires an ally target");
                return true;
            };
            let n = var(c, k, VarKey::ImitationLearningPower, 2);
            let existing = c.cr(who).power_list().into_iter().find(|&p|
                c.powers[p as usize].id == PowerId::ImitationLearning
                    && c.powers[p as usize].target == Some(player));
            if let Some(p) = existing {
                c.modify_power_instance(p, n, Some(who), Some(k));
            } else if let Some(p) = c.apply_power_to(who, PowerId::ImitationLearning, n, Some(who)) {
                c.powers[p as usize].target = Some(player);
            }
        }
        _ => return false,
    }
    true
}

/// Choice continuations.
pub(crate) fn resolve(c: &mut Combat, r: Resolver, selected: &[KRef]) -> bool {
    let ChoiceSrc::Card(id) = r.src else { return false };
    match id {
        CardId::Hologram => {
            if let Some(&q) = selected.first() {
                move_to_hand(c, q);
            }
        }
        CardId::Scavenge => {
            if let Some(&q) = selected.first() {
                exhaust(c, q);
            }
            let e = var(c, r.k, VarKey::Energy, 2);
            self_power(c, r.k, PowerId::EnergyNextTurn, e);
        }
        _ => return false,
    }
    true
}

/// RocketPunch.AfterCardGeneratedForCombat: each Status its owner creates for itself costs it
/// 1 less until played (EnergyCost.AddUntilPlayed(-1)), across turns.
pub(crate) fn on_after_card_generated(c: &mut Combat, listener: KRef, generated: KRef, creator: Option<CId>) {
    if c.cards[listener as usize].id != CardId::RocketPunch || !c.cards[generated as usize].is_status() {
        return;
    }
    let owner = c.cards[listener as usize].owner;
    if creator != Some(owner) || c.cards[generated as usize].owner != owner {
        return;
    }
    c.cards[listener as usize].add_energy_cost(-1, crate::card::CostExpiry::Played);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{rng::Rng, run::{RunManager, RunOptions}};

    #[test]
    fn overclock_adds_its_burn_after_a_draw_suspended_by_stratagem() {
        // Overclock.cs awaits Draw before adding the Burn; the empty draw pile's shuffle
        // awaits StratagemPower.AfterShuffle's selection (StratagemPower.cs:17-27).
        let mut run=RunManager::new(7,RunOptions::default()).run_ctx().clone();
        run.relics.clear();
        let mut c=Combat::new(run,1);
        c.setup_encounter("CORPSE_SLUGS_NORMAL",&mut Rng::new(7));
        c.start_combat();
        c.apply_power_to(0,PowerId::Stratagem,1,Some(0));
        c.players[0].energy=3;
        c.players[0].hand.clear();c.players[0].draw.clear();c.players[0].discard.clear();
        for _ in 0..5 {
            let q=c.new_card(0,CardId::StrikeDefect,false).unwrap();c.players[0].discard.push(q);
        }
        let k=c.new_card(0,CardId::Overclock,false).unwrap();c.players[0].hand.push(k);
        assert!(c.play_card(0,0,None));
        assert!(c.fault.is_none(),"{:?}",c.fault);
        assert!(c.pending_choice.is_some(),"Stratagem's selection suspends the draw");
        assert!(c.players[0].discard.is_empty(),"no Burn before the draw finishes");
        assert!(c.resolve_pending_choice(Some(0)));
        assert!(c.fault.is_none(),"{:?}",c.fault);
        assert!(c.pending_choice.is_none());
        assert_eq!(c.players[0].hand.len(),3,"Stratagem's pick, then Overclock's two draws");
        let burns=c.players[0].discard.iter().filter(|&&q|c.cards[q as usize].id==CardId::Burn).count();
        assert_eq!(burns,1);
        assert!(c.hist.finished_plays.iter().any(|&(_,_,q)|q==k));
    }

    #[test]
    fn feral_counts_earlier_attacks_by_their_play_energy_value() {
        // FeralPower.cs:33 counts Resources.EnergyValue == 0: an autoplay's is the card's cost
        // (CardCmd.cs:123-129), a manual play's the energy paid before Chemical X (PlayCardAction.cs:96-100).
        let setup=|relics:&[crate::tables::RelicId]|{
            let mut run=RunManager::new(7,RunOptions::default()).run_ctx().clone();
            run.relics=relics.iter().map(|&id|crate::relic::Relic::new(id)).collect();
            let mut c=Combat::new(run,1);
            c.setup_encounter("CORPSE_SLUGS_NORMAL",&mut Rng::new(7));
            c.start_combat();
            c.players[0].hand.clear();c.players[0].draw.clear();c.players[0].discard.clear();
            c
        };
        let claw_returns_after_feral=|c:&mut Combat|{
            c.apply_power_to(0,PowerId::Feral,1,Some(0));
            let claw=c.new_card(0,CardId::Claw,false).unwrap();
            c.players[0].hand.push(claw);
            assert!(c.play_card(0,0,Some(0)),"{:?}",c.fault);
            assert!(c.fault.is_none(),"{:?}",c.fault);
            c.players[0].hand.contains(&claw)
        };
        let mut havoc=setup(&[]);
        havoc.players[0].energy=3;
        let bash=havoc.new_card(0,CardId::Bash,false).unwrap();
        havoc.players[0].draw.push(bash);
        let k=havoc.new_card(0,CardId::Havoc,false).unwrap();
        havoc.players[0].hand.push(k);
        assert!(havoc.play_card(0,0,None),"{:?}",havoc.fault);
        assert!(havoc.hist.play_start_cards.contains(&bash));
        assert!(claw_returns_after_feral(&mut havoc),"an autoplayed 2-cost Bash has EnergyValue 2");
        let mut chemical=setup(&[crate::tables::RelicId::ChemicalX]);
        chemical.players[0].energy=0;
        let whirlwind=chemical.new_card(0,CardId::Whirlwind,false).unwrap();
        chemical.players[0].hand.push(whirlwind);
        assert!(chemical.play_card(0,0,None),"{:?}",chemical.fault);
        assert!(chemical.hist.play_start_cards.contains(&whirlwind));
        assert!(!claw_returns_after_feral(&mut chemical),"a Whirlwind paid with 0 energy has EnergyValue 0");
    }

    fn feral_combat() -> Combat {
        let mut run=RunManager::new(7,RunOptions::default()).run_ctx().clone();
        run.relics.clear();
        let mut c=Combat::new(run,1);
        c.setup_encounter("CORPSE_SLUGS_NORMAL",&mut Rng::new(7));
        c.start_combat();
        c.players[0].hand.clear();c.players[0].draw.clear();c.players[0].discard.clear();
        c
    }

    fn play_new_claw(c:&mut Combat)->KRef {
        let claw=c.new_card(0,CardId::Claw,false).unwrap();
        c.players[0].hand.insert(0,claw);
        assert!(c.play_card(0,0,Some(0)),"{:?}",c.fault);
        assert!(c.fault.is_none(),"{:?}",c.fault);
        claw
    }

    #[test]
    fn feral_stacking_keeps_its_count_of_returned_attacks() {
        // PowerCmd.cs:116-120 stacks an existing Feral through ModifyAmount; only a new
        // instance runs AfterApplied (PowerCmd.cs:157-159), which recounts this turn's plays.
        let mut c=feral_combat();
        let feral=c.apply_power_to(0,PowerId::Feral,1,Some(0)).unwrap();
        let first=play_new_claw(&mut c);
        assert!(c.players[0].hand.contains(&first));
        assert_eq!(c.powers[feral as usize].vars[0],1);
        assert!(c.play_card(0,0,Some(0)),"{:?}",c.fault);
        assert!(c.players[0].discard.contains(&first),"Feral 1 has returned its one Attack");
        assert_eq!(c.apply_power_to(0,PowerId::Feral,1,Some(0)),Some(feral));
        assert_eq!(c.powers[feral as usize].amount,2);
        assert_eq!(c.powers[feral as usize].vars[0],1,"stacking does not recount");
        let second=play_new_claw(&mut c);
        assert!(c.players[0].hand.contains(&second),"the second Feral returns another Attack");
    }

    #[test]
    fn feral_does_not_return_a_history_course_dupe() {
        // FeralPower.ModifyCardPlayResultLocation returns early for card.IsDupe.
        let mut c=feral_combat();
        c.players[0].turn_number=2;
        let previous=c.new_card(0,CardId::Claw,false).unwrap();
        c.hist.finished_plays.push((0,1,previous));
        let mut relic=crate::relic::Relic::new(crate::tables::RelicId::HistoryCourse);
        relic.owner=0;
        c.run.relics.push(relic);
        let feral=c.apply_power_to(0,PowerId::Feral,1,Some(0)).unwrap();
        let cards=c.cards.len();
        c.fire(crate::tables::Hook::AfterAutoPrePlayPhaseEntered,crate::hooks::Ev::Creature(0),None);
        assert!(c.fault.is_none(),"{:?}",c.fault);
        let dupe=cards as KRef;
        assert!(c.cards[dupe as usize].cv.is_dupe && c.hist.play_start_cards.contains(&dupe));
        assert!(!c.players[0].hand.contains(&dupe));
        assert_eq!(c.powers[feral as usize].vars[0],0,"the dupe uses up no return");
        let claw=play_new_claw(&mut c);
        assert!(c.players[0].hand.contains(&claw));
    }

    #[test]
    fn hello_world_cards_count_as_created_by_their_owner() {
        // HelloWorldPower.cs:28 adds its Commons with Owner.Player as the creator, which
        // Supermassive's count (generated_by_creator) and Rocket Punch read.
        let mut run=RunManager::new(7,RunOptions::default()).run_ctx().clone();
        run.relics.clear();
        let mut c=Combat::new(run,1);
        c.setup_encounter("CORPSE_SLUGS_NORMAL",&mut Rng::new(7));
        c.set_character_pool(0,crate::character::Character::Defect).unwrap();
        c.start_combat();
        c.apply_power_to(0,PowerId::HelloWorld,2,Some(0));
        let before=(c.hist.generated_by_creator[0],c.hist.generated_by_player_combat);
        c.end_player_turn();
        assert!(c.fault.is_none(),"{:?}",c.fault);
        assert_eq!((c.hist.generated_by_creator[0],c.hist.generated_by_player_combat),(before.0+2,before.1+2));
    }

    #[test]
    fn rocket_punch_costs_one_less_per_status_until_played_across_turns() {
        // Seed 45148650401204: Boost Away's Dazed lets Rocket Punch cost 1 on the next turn.
        let mut run=RunManager::new(7,RunOptions::default()).run_ctx().clone();
        run.relics.clear();
        let mut c=Combat::new(run,1);
        c.setup_encounter("CORPSE_SLUGS_NORMAL",&mut Rng::new(7));
        c.start_combat();
        let punch=c.new_card(0,CardId::RocketPunch,false).unwrap();
        c.players[0].draw.push(punch);
        let dazed=c.new_card(0,CardId::Dazed,false).unwrap();
        c.add_generated_card(dazed,PileKind::Discard,crate::combat::PilePos::Bottom,true);
        assert_eq!(c.cards[punch as usize].cost,1);
        c.cards[punch as usize].end_of_turn_cleanup();
        assert_eq!(c.cards[punch as usize].cost,1);
    }

    #[test]
    fn rocket_punch_ignores_a_status_created_by_a_monster_or_a_teammate() {
        // RocketPunch.cs:37-40 returns unless the creator is its owner; monsters pass null.
        let mut run=RunManager::new(7,RunOptions::default()).run_ctx().clone();
        run.relics.clear();
        let mut c=Combat::new(run,1);
        let teammate=c.add_player(70,70,3,0,&[]);
        c.setup_encounter("CORPSE_SLUGS_NORMAL",&mut Rng::new(7));
        c.start_combat();
        let punch=c.new_card(0,CardId::RocketPunch,false).unwrap();
        c.players[0].draw.push(punch);
        c.create_card_in_pile(0,CardId::Dazed,false,PileKind::Discard,crate::combat::PilePos::Bottom).unwrap();
        let slimed=c.new_card(0,CardId::Slimed,false).unwrap();
        c.add_generated_card_by(slimed,PileKind::Discard,crate::combat::PilePos::Bottom,Some(teammate));
        assert_eq!(c.cards[punch as usize].cost,2);
    }
}
