//! Every concrete Fool power hook, ported from Models/Powers in a6cc282c.
//! Scalar instance data uses Power.vars; Encore's identity list lives with its owner.
use crate::{
    card::{CId, KRef},
    combat::{Combat, PileKind, Props},
    creature::{PRef, Side},
    tables::{CardId, PowerId},
};
use super::{melody::MelodyTags, runtime::{apply, generate, is_impaled, stat, tags, ArrowEvent}};

fn id(c: &Combat, p: PRef) -> PowerId { c.powers[p as usize].id }
fn own(c: &Combat, p: PRef) -> CId { c.powers[p as usize].owner }
fn n(c: &Combat, p: PRef) -> i32 { c.powers[p as usize].amount }
fn decrement(c: &mut Combat, p: PRef) { c.modify_power_instance(p, -1, None, None); }

pub fn arrow_event(c: &mut Combat, p: PRef, event: ArrowEvent) {
    let owner = own(c, p);
    let value = n(c, p);
    match (id(c, p), event) {
        (PowerId::CoveringFire, ArrowEvent::Shot { owner: shooter, source: Some(_), .. })
            if owner == shooter => {
            for teammate in c.teammates_of(owner) {
                if teammate != owner && c.cr(teammate).is_alive() && c.players.is_player(teammate) {
                    c.power_gain_unpowered_block(teammate, value);
                }
            }
        }
        (PowerId::ExplosiveArrows, ArrowEvent::Impaled { owner: shooter, target, .. })
            if c.players[shooter].fool.arrows.impaled.iter()
                .find(|power| power.target == target).is_some_and(|power| {
                    power.arrows.first().is_some_and(|&slot| c.players[shooter].fool.arrows.arrows[slot].owner == owner)
                }) => {
            for enemy in c.hittable_enemies() {
                c.deal_damage(Some(owner), enemy, value, Props::UNPOWERED);
            }
        }
        (PowerId::Yah, ArrowEvent::Dislodged { owner: shooter, .. })
            if owner == shooter && c.powers[p as usize].vars[0] == 0 => {
            c.powers[p as usize].vars[0] = 1;
            if !c.is_over_or_ending() { c.players[owner].energy += value; }
        }
        _ => {}
    }
}

pub fn before_side_turn_start(c: &mut Combat, p: PRef, participants: &[CId]) -> bool {
    match id(c, p) {
        PowerId::Lullaby | PowerId::Yah => {
            if participants.contains(&own(c, p)) { c.powers[p as usize].vars[0] = 0; }
        }
        _ => return false,
    }
    true
}

pub fn after_side_turn_start(c: &mut Combat, p: PRef, participants: &[CId]) -> bool {
    let owner = own(c, p);
    match id(c, p) {
        PowerId::Archery | PowerId::HiddenRoots => {
            if participants.contains(&owner) {
                let power = if id(c, p) == PowerId::Archery { PowerId::Aim } else { PowerId::Stretch };
                apply(c, owner, power, n(c, p), owner, None);
            }
        }
        PowerId::ConductorsBaton => {
            if participants.contains(&owner) { c.remove_power(owner, p); }
        }
        _ => return false,
    }
    true
}

pub fn before_hand_draw(c: &mut Combat, p: PRef, player: CId) -> bool {
    let owner = own(c, p);
    match id(c, p) {
        PowerId::Ennui => {
            if owner == player { generate(c, owner, player, CardId::Sadness, c.powers[p as usize].vars[0], false, PileKind::Hand); }
        }
        PowerId::MythicForm => {
            if owner == player {
                let pool = crate::content::cards_fool::tarot_pool(c);
                if pool.is_empty() { return true; }
                for _ in 0..n(c, p) {
                    let index = c.run.rngs.combat_card_selection.choice_index(pool.len());
                    if let Some(card) = c.new_card(owner, pool[index], false) {
                        c.add_generated_card(card, PileKind::Hand, crate::combat::PilePos::Bottom, true);
                    }
                }
            }
        }
        _ => return false,
    }
    true
}

pub fn modify_hand_draw(c: &Combat, p: PRef, player: CId, count: i32) -> Option<i32> {
    let own = own(c, p) == player;
    match id(c, p) {
        PowerId::Ennui => Some(count + if own { n(c, p) } else { 0 }),
        PowerId::Amnesia => Some(if own { (count - 2).max(0) } else { count }),
        _ => None,
    }
}

pub fn after_player_turn_start(c: &mut Combat, p: PRef, player: CId) -> bool {
    let owner = own(c, p);
    match id(c, p) {
        PowerId::Amnesia => {
            if player == owner { c.players[owner].energy = (c.players[owner].energy - 1).max(0); }
        }
        PowerId::Ecstasy => {
            if player == owner {
                let mut cards: Vec<_> = c.players[owner].hand.iter().copied()
                    .filter(|&k| c.cards[k as usize].id == CardId::Sadness).collect();
                if !cards.is_empty() {
                    crate::flow::dotnet_sort_cards(&mut cards, &c.cards);
                    c.run.rngs.combat_card_selection.shuffle(&mut cards);
                    cards.truncate(n(c, p).max(0) as usize);
                    crate::content::cards_fool::transform_cards(c, &cards, CardId::Joy, false);
                }
            }
        }
        _ => return false,
    }
    true
}

pub fn after_auto_post_play(c: &mut Combat, p: PRef, player: CId) -> bool {
    if id(c, p) != PowerId::Simpleton { return false; }
    if player == own(c, p) { simpleton_plays(c, p, n(c, p)); }
    true
}

fn simpleton_plays(c: &mut Combat, p: PRef, count: i32) {
    let owner = own(c, p);
    let depth = c.pending_play.len();
    for remaining in (0..count).rev() {
        let mut candidates = Vec::new();
        let mut lowest = i32::MAX;
        for card in c.players[owner].hand.to_vec() {
            if c.card_keywords(card) & crate::tables::KW_UNPLAYABLE != 0 { continue; }
            let cost = if c.cards[card as usize].x_cost { 999_999_999 }
                else { c.modified_card_cost(owner, card) };
            if cost < lowest { candidates.clear(); lowest = cost; }
            if cost == lowest { candidates.push(card); }
        }
        if !candidates.is_empty() {
            let index = c.run.rngs.combat_card_selection.choice_index(candidates.len());
            c.auto_play_card(candidates[index], None, false);
        }
        if c.pending_choice.is_some() || c.signalled_setup_choice.is_some() {
            if remaining > 0 {
                c.players[owner].fool.simpleton_pending.push(super::SimpletonPending {
                    power: p, remaining, depth,
                });
            }
            return;
        }
        if c.fault.is_some() { return; }
    }
}

/// B's awaited AutoPostPlay walker resumes this before advancing its listener.
pub fn resume_auto_post_play(c: &mut Combat, owner: CId) {
    let depth = c.pending_play.len();
    let index = c.players[owner].fool.simpleton_pending.iter().rposition(|work| work.depth == depth);
    if let Some(index) = index {
        let work = c.players[owner].fool.simpleton_pending.remove(index);
        simpleton_plays(c, work.power, work.remaining);
    }
}

pub fn after_applied(c: &mut Combat, p: PRef) -> bool {
    match id(c, p) {
        PowerId::Lullaby => {
            let owner = own(c, p);
            c.powers[p as usize].vars[0] = i32::from(c.players[owner].fool.melody.melodies_this_turn() >= 3);
        }
        PowerId::Encore => { c.powers[p as usize].vars[0] = 0; }
        _ => return false,
    }
    true
}

/// play_id identifies the CardPlay, not merely its CardModel or KRef.
pub fn before_card_played(c: &mut Combat, p: PRef, k: KRef, play_id: i32) -> bool {
    let owner = own(c, p);
    let card_owner = c.cards[k as usize].owner;
    match id(c, p) {
        PowerId::Stretch => {
            if card_owner == owner && c.stretch_counts_card(k) && c.powers[p as usize].vars[0] == 0 {
                let value = n(c, p);
                c.powers[p as usize].vars = [play_id, value, 0, k as i32 + 1];
            }
        }
        PowerId::Encore => {
            if card_owner == owner {
                let list = &mut c.players[owner].fool.encore_cards;
                if let Some((_, cards)) = list.iter_mut().find(|(power, _)| *power == p) { cards.push(k); }
                else { list.push((p, vec![k])); }
            }
        }
        _ => return false,
    }
    true
}

pub fn should_play(c: &Combat, p: PRef, k: KRef) -> Option<bool> {
    if id(c, p) != PowerId::Encore { return None; }
    let owner = own(c, p);
    if c.cards[k as usize].owner != owner { return Some(true); }
    let playing = c.players[owner].fool.encore_cards.iter().find(|(power, _)| *power == p)
        .map_or(0, |(_, cards)| cards.len() as i32);
    Some(c.powers[p as usize].vars[0] + playing < n(c, p))
}

pub fn modify_cost(c: &Combat, p: PRef, k: KRef, original: i32) -> Option<i32> {
    if id(c, p) != PowerId::Ensemble { return None; }
    let applies = c.cards[k as usize].owner != own(c, p);
    Some(if applies && matches!(c.card_pile(k), PileKind::Hand | PileKind::Play) { 0 } else { original })
}

pub fn modify_play_count(c: &Combat, p: PRef, k: KRef, count: i32) -> Option<i32> {
    if id(c, p) != PowerId::KiVerse { return None; }
    let melody = tags(c, k);
    Some(count + i32::from(c.cards[k as usize].owner == own(c, p)
        && (melody.contains(MelodyTags::WAH) || melody.contains(MelodyTags::CHO))))
}

pub fn after_modifying_play_count(c: &mut Combat, p: PRef) -> bool {
    if id(c, p) != PowerId::KiVerse { return false; }
    decrement(c, p);
    true
}

pub fn after_card_played(c: &mut Combat, p: PRef, k: KRef, play_id: i32) -> bool {
    let owner = own(c, p);
    let card_owner = c.cards[k as usize].owner;
    let value = n(c, p);
    let tag = tags(c, k);
    match id(c, p) {
        PowerId::Stretch => {
            if c.powers[p as usize].vars[0] == play_id {
                let consumed = c.powers[p as usize].vars[1];
                let gave_block = c.powers[p as usize].vars[2] != 0;
                c.powers[p as usize].vars[0] = 0;
                c.powers[p as usize].vars[2] = 0;
                if gave_block { c.modify_power_instance(p, -consumed, None, None); }
            }
        }
        PowerId::Encore => {
            if owner == card_owner
                && let Some((_, cards)) = c.players[owner].fool.encore_cards.iter_mut().find(|(power, _)| *power == p)
                && let Some(index) = cards.iter().position(|&card| card == k) {
                cards.remove(index);
                c.powers[p as usize].vars[0] += 1;
            }
        }
        PowerId::Ensemble => {
            if owner != card_owner && c.play_is_last_in_series() {
                decrement(c, p);
            }
        }
        PowerId::Tune => {
            if owner == card_owner && tag.contains(MelodyTags::KI)
                && c.players[owner].fool.melody.is_first_play(play_id as u64, MelodyTags::KI) {
                let mut cards: Vec<_> = c.players[owner].hand.iter().copied()
                    .filter(|&q| c.cards[q as usize].is_upgradable()).collect();
                c.run.rngs.combat_card_selection.shuffle(&mut cards);
                for q in cards.into_iter().take(value.max(0) as usize) { c.upgrade_card(q); }
            }
        }
        PowerId::Lullaby => {
            if owner == card_owner && !c.is_over && c.powers[p as usize].vars[0] == 0
                && c.players[owner].fool.melody.melodies_this_turn() >= 3 {
                c.powers[p as usize].vars[0] = 1;
                c.power_gain_unpowered_block(owner, value);
            }
        }
        PowerId::Motif | PowerId::LostLute => {
            if owner == card_owner {
                let first = MelodyTags::ALL.into_iter().filter(|&t| tag.contains(t)
                    && c.players[owner].fool.melody.started_count(t) == 1).count() as i32;
                if first > 0 {
                    if id(c, p) == PowerId::Motif { c.draw_cards_for_branch(owner, first * value); }
                    else { c.auto_play_from_draw(owner, (first * value).max(0) as usize, false); }
                }
            }
        }
        PowerId::SongPath | PowerId::ViolentChord => {
            let required = if id(c, p) == PowerId::SongPath { MelodyTags::CHO } else { MelodyTags::WAH };
            if owner == card_owner && tag.contains(required)
                && c.players[owner].fool.melody.is_first_play(play_id as u64, required) {
                if required == MelodyTags::CHO { c.power_gain_unpowered_block(owner, value); }
                else {
                    for enemy in c.hittable_enemies() { c.deal_damage(Some(owner), enemy, value, Props::UNPOWERED); }
                }
            }
        }
        _ => return false,
    }
    true
}

pub fn after_card_generated(c: &mut Combat, p: PRef, k: KRef, creator: Option<CId>) -> bool {
    if id(c, p) != PowerId::AllIsWell { return false; }
    let owner = own(c, p);
    if creator == Some(owner) && c.cards[k as usize].id == CardId::Sadness {
        c.power_gain_unpowered_block(owner, n(c, p));
    }
    true
}

pub fn after_side_turn_end(c: &mut Combat, p: PRef, side: Side, participants: &[CId]) -> bool {
    let owner = own(c, p);
    match id(c, p) {
        PowerId::Quietus | PowerId::ShowOff | PowerId::Encore | PowerId::KiVerse => {
            if participants.contains(&owner) { c.remove_power(owner, p); }
        }
        PowerId::Amnesia | PowerId::DislikeYou => {
            if side == Side::Player { c.remove_power(owner, p); }
        }
        // ChoBarbs is the only concrete TemporaryThornsPower.
        PowerId::ChoBarbs => {
            if c.cr(owner).side != side {
                let value = n(c, p);
                c.remove_power(owner, p);
                if let Some(thorns) = c.find_power(owner, PowerId::Thorns) {
                    c.modify_power_instance(thorns, -value, Some(owner), None);
                }
            }
        }
        _ => return false,
    }
    true
}

pub fn before_thorns_applied(c: &mut Combat, power: PowerId, target: CId, value: i32,
    applier: CId, source: Option<KRef>) -> bool {
    if power != PowerId::ChoBarbs { return false; }
    apply(c, target, PowerId::Thorns, value, applier, source);
    true
}

pub fn after_power_amount_changed(c: &mut Combat, p: PRef, changed: PRef, delta: i32,
    applier: Option<CId>, source: Option<KRef>) -> bool {
    if id(c, p) != PowerId::ChoBarbs { return false; }
    if p == changed && delta != n(c, p) {
        c.apply_power_from(own(c, p), PowerId::Thorns, delta, applier, source);
    }
    true
}

pub fn before_attack(c: &mut Combat, p: PRef, command: i32, attacker: Option<CId>,
    props: Props, source: Option<KRef>) -> bool {
    if !matches!(id(c, p), PowerId::Aim | PowerId::Quietus) { return false; }
    if attacker == Some(own(c, p)) && props.is_powered_attack() && props.has(Props::FROM_ARROW)
        && c.powers[p as usize].vars[0] == 0 {
        let value = n(c, p);
        c.powers[p as usize].vars = [command, value, source.map_or(0, |k| k as i32 + 1), 0];
    }
    true
}

pub fn after_attack(c: &mut Combat, p: PRef, command: i32) -> bool {
    if !matches!(id(c, p), PowerId::Aim | PowerId::Quietus) { return false; }
    if c.powers[p as usize].vars[0] == command {
        if id(c, p) == PowerId::Aim {
            c.modify_power_instance(p, -c.powers[p as usize].vars[1], None, None);
        } else { c.remove_power(own(c, p), p); }
    }
    true
}

pub fn damage_additive(c: &Combat, p: PRef, dealer: Option<CId>, props: Props,
    source: Option<KRef>) -> Option<i32> {
    if id(c, p) != PowerId::Aim { return None; }
    if dealer != Some(own(c, p)) || !props.is_powered_attack() || !props.has(Props::FROM_ARROW) {
        return Some(0);
    }
    let state = c.powers[p as usize].vars;
    if state[0] != 0 && source.is_some_and(|k| state[2] != k as i32 + 1) { return Some(0); }
    let multiplier = source.filter(|&k| c.cards[k as usize].id == CardId::HeavyShot)
        .map_or(1, |k| stat(c, k, "aim_multiplier", 3, 4));
    Some(n(c, p) * multiplier)
}

pub fn damage_multiplicative(c: &Combat, p: PRef, target: Option<CId>, dealer: Option<CId>,
    props: Props, source: Option<KRef>) -> Option<f64> {
    let owner = own(c, p);
    let powered = props.is_powered_attack();
    let arrow = props.has(Props::FROM_ARROW);
    let value = n(c, p) as f64;
    match id(c, p) {
        PowerId::Honing => Some(if dealer == Some(owner) && powered && arrow { 1.0 + value / 100.0 } else { 1.0 }),
        PowerId::DislikeYou => Some(if target == Some(owner) && powered && arrow { 1.0 + value / 100.0 } else { 1.0 }),
        PowerId::ConductorsBaton => Some(if target == Some(owner) && powered { 0.75 } else { 1.0 }),
        PowerId::SerratedArrows => Some(if powered && dealer.is_some_and(|dealer|
            dealer == owner || c.players[owner].pets.contains(&dealer))
            && target.is_some_and(|t| is_impaled(c, t)) { 1.0 + value / 100.0 } else { 1.0 }),
        PowerId::Quietus => {
            let state = c.powers[p as usize].vars;
            Some(if dealer == Some(owner) && powered && arrow
                && !(state[0] != 0 && source.is_some_and(|k| state[2] != k as i32 + 1)) { value } else { 1.0 })
        }
        _ => None,
    }
}

/// fatal_allowed is the source's Powers.All(ShouldOwnerDeathTriggerFatal), not IsDead.
pub fn after_death(c: &mut Combat, p: PRef, target: CId, fatal_allowed: bool,
    source: Option<KRef>) -> bool {
    let owner = own(c, p);
    match id(c, p) {
        PowerId::Impaled => {
            if owner == target && let Some(applier) = c.powers[p as usize].applier {
                c.fool_impaled_death(applier, target, source);
            }
        }
        PowerId::Compost => {
            if c.cr(target).side != c.cr(owner).side {
                let value = n(c, p);
                for teammate in c.teammates_of(owner) {
                    if c.players.is_player(teammate) && c.cr(teammate).is_alive() && !c.is_over_or_ending() {
                        c.players[teammate].energy += value;
                    }
                }
            }
        }
        PowerId::ShowOff => {
            if c.cr(target).side != c.cr(owner).side && fatal_allowed {
                let card = c.powers[p as usize].vars[0] - 1;
                if card >= 0 {
                    let card = card as KRef;
                    let value = n(c, p);
                    if let Some(key) = crate::tables::VarKey::from_name("aim_power") {
                        if let Some((_, amount)) = c.cards[card as usize].vars.iter_mut().find(|(k, _)| *k == key) {
                            *amount += value;
                        }
                        if let Some(index) = c.cards[card as usize].deck_version {
                            let deck_owner = c.cards[card as usize].deck_owner;
                            if let Some((_, amount)) = c.player_deck_mut(deck_owner)[index as usize].vars.iter_mut().find(|(k, _)| *k == key) {
                                *amount += value;
                            }
                        }
                    }
                }
                c.remove_power(owner, p);
            }
        }
        _ => return false,
    }
    true
}
