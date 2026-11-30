//! ArrowCmd's command ordering and the three arrow hook dispatches.
use crate::{
    card::{CId, KRef},
    combat::{Combat, PileKind, PilePos, Props},
    creature::PRef,
    tables::{CardId, CardTag, PowerId},
};
use super::melody::MelodyTags;

pub fn amount(c: &Combat, owner: CId, id: PowerId) -> i32 { c.power_amount(owner, id) }

pub fn apply(c: &mut Combat, target: CId, id: PowerId, n: i32,
    applier: CId, source: Option<KRef>) -> Option<PRef> {
    c.apply_power_from(target, id, n, Some(applier), source)
}

pub fn remove(c: &mut Combat, owner: CId, id: PowerId) {
    if let Some(p) = c.find_power(owner, id) { c.remove_power(owner, p); }
}

pub fn tags(c: &Combat, k: KRef) -> MelodyTags {
    let card = &c.cards[k as usize];
    MelodyTags([(CardTag::Wah, MelodyTags::WAH), (CardTag::Cho, MelodyTags::CHO), (CardTag::Ki, MelodyTags::KI)]
        .into_iter().filter(|&(tag, _)| card.has_tag(tag)).fold(0, |bits, (_, melody)| bits | melody.0))
}

pub fn has_tag(c: &Combat, k: KRef, tag: CardTag) -> bool { c.cards[k as usize].has_tag(tag) }

pub fn stat(c: &Combat, k: KRef, key: &str, base: i32, upgraded: i32) -> i32 {
    crate::tables::VarKey::from_name(key).and_then(|key| c.cards[k as usize].var(key))
        .unwrap_or(if c.cards[k as usize].upgraded { upgraded } else { base })
}

/// Source-spec entry -> engine id: D declares `<ENTRY>_CARD` where a power shares the entry.
pub fn card_id(entry: &str) -> Option<CardId> {
    CardId::from_name(entry).or_else(|| CardId::from_name(&format!("{entry}_CARD")))
}

pub fn generate(c: &mut Combat, owner: CId, creator: CId, id: CardId, n: i32,
    upgraded: bool, pile: PileKind) -> Vec<KRef> {
    let cards: Vec<_> = (0..n.max(0)).filter_map(|_| c.new_card(owner, id, upgraded)).collect();
    c.add_generated_card_batch_by(&cards, pile, PilePos::Bottom, Some(creator));
    cards
}

pub fn is_impaled(c: &Combat, target: CId) -> bool {
    c.players.iter().any(|p| p.fool.arrows.is_impaled(target))
}

/// Called with the recorder's CardGenerated creator before generated-card listeners.
pub fn record_generated(c: &mut Combat, card: KRef, creator: Option<CId>) {
    if c.cards[card as usize].id == CardId::Sadness && let Some(creator) = creator {
        c.players[creator].fool.sadness_generated += 1;
    }
}

impl Combat {
    /// CombatState.GetTeammatesOf includes self, pets and dead teammates.
    /// Callers apply their own source-specific IsAlive/IsPlayer predicates.
    pub fn teammates_of(&self, owner: CId) -> Vec<CId> {
        self.all_creatures().into_iter().filter(|&id| self.cr(id).side == self.cr(owner).side).collect()
    }

    pub fn gain_arrow_slot(&mut self, owner: CId) {
        self.players[owner].fool.arrows.gain_slot();
    }

    /// CardPile.AddInternal (CardPile.cs:86-89): a Shoot card entering a combat pile while
    /// combat is in progress gives an owner whose character has no base arrow slot, and who
    /// has no arrow yet, its first slot. Deck population precedes IsInProgress.
    pub(crate) fn shoot_card_entered_combat_pile(&mut self, k: KRef) {
        let owner = self.cards[k as usize].owner;
        let player = &self.players[owner];
        if self.combat_started && has_tag(self, k, CardTag::Shoot)
            && player.character.map_or(0, |ch| ch.base_arrow_slots()) == 0
            && player.fool.arrows.arrows.is_empty() {
            self.gain_arrow_slot(owner);
        }
    }

    pub fn available_arrows(&self, owner: CId) -> usize {
        self.players[owner].fool.arrows.available_count()
    }

    pub fn try_shoot_arrow(&mut self, owner: CId, source: Option<KRef>) -> Option<usize> {
        let slot = self.players[owner].fool.arrows.try_shoot();
        if let Some(slot) = slot { self.players[owner].fool.arrow_shots.push(slot); }
        self.fool_arrow_event(ArrowEvent::Shot { owner, slot, source });
        slot
    }

    /// Called by the shot's post-attack continuation, not at its first hit.
    pub fn impale_arrow(&mut self, owner: CId, slot: usize, target: CId, source: Option<KRef>) {
        self.players[owner].fool.arrows.impale(slot, target);
        self.sync_impaled_power(owner, target, source);
        self.fool_arrow_event(ArrowEvent::Impaled { owner, slot, target, source });
        if self.cr(target).is_dead()
            && self.players[owner].fool.arrows.impaled.iter().any(|p| p.target == target && p.arrows.contains(&slot)) {
            self.dislodge_arrow(owner, target, source, false);
        }
    }

    /// ArrowCmd.ImpaleTarget retrieves the arrow when its target died after the shot.
    pub fn retrieve_arrow(&mut self, owner: CId, slot: usize) {
        self.players[owner].fool.arrows.retrieve(slot);
    }

    pub fn dislodge_arrow(&mut self, owner: CId, target: CId, source: Option<KRef>, remove_empty: bool) {
        let event = self.players[owner].fool.arrows.begin_dislodge(target);
        self.fool_arrow_event(ArrowEvent::Dislodged { owner, slot: event.slot, target, source });
        self.players[owner].fool.arrows.finish_dislodge(event);
        if remove_empty { self.players[owner].fool.arrows.remove_if_no_arrows(target); }
        self.sync_impaled_power(owner, target, source);
    }

    pub fn retrieve_all_arrows(&mut self, owner: CId, target: CId, source: Option<KRef>) {
        while self.players[owner].fool.arrows.impaled.iter()
            .any(|p| p.target == target && !p.arrows.is_empty()) {
            self.dislodge_arrow(owner, target, source, true);
        }
    }

    /// Invoke from the Impaled instance's AfterDamageReceived listener.
    pub fn fool_impaled_damage(&mut self, applier: CId, target: CId, dealer: Option<CId>,
        props: Props, source: Option<KRef>) {
        let source_owner = source.filter(|_| dealer.is_some()).map(|k| self.cards[k as usize].owner);
        if source_owner.is_some_and(|owner| self.players[applier].fool.arrows
            .after_damage_received(target, owner, props.is_powered_attack())) {
            self.dislodge_arrow(applier, target, source, true);
        } else {
            self.sync_impaled_power(applier, target, source);
        }
    }

    /// ImpaledPower.AfterDeath also fires for removal-prevented deaths.
    pub fn fool_impaled_death(&mut self, applier: CId, target: CId, source: Option<KRef>) {
        if !self.cr(applier).is_dead() {
            self.retrieve_all_arrows(applier, target, source);
            self.players[applier].fool.arrows.impaled.retain(|p| p.target != target);
            self.sync_impaled_power(applier, target, source);
        }
    }

    fn sync_impaled_power(&mut self, owner: CId, target: CId, source: Option<KRef>) {
        let id = PowerId::Impaled;
        let attached = self.cr(target).power_list().into_iter().find(|&p| {
            let p = &self.powers[p as usize];
            p.id == id && p.applier == Some(owner)
        });
        let counter = self.players[owner].fool.arrows.impaled.iter()
            .find(|p| p.target == target).map(|p| p.hit_counter);
        match (attached, counter) {
            (Some(p), None) => self.remove_power(target, p),
            (Some(p), Some(counter)) => self.powers[p as usize].vars[0] = counter,
            (None, Some(counter)) => {
                if let Some(p) = self.apply_power_from(target, id, 1, Some(owner), source) {
                    self.powers[p as usize].vars[0] = counter;
                }
            }
            (None, None) => {}
        }
    }

    fn fool_arrow_event(&mut self, event: ArrowEvent) {
        if self.is_over_or_ending() { return; }
        // CombatState.IterateHookListeners snapshots powers, then each owner's
        // relics and all five card piles, before invoking any listener.
        let mut listeners = Vec::new();
        for who in self.all_creatures() {
            listeners.extend(self.cr(who).power_list().into_iter().map(ArrowListener::Power));
            if self.players.is_player(who) && self.players[who].hooks_active {
                listeners.extend(self.run.relics.iter().enumerate()
                    .filter(|(_, r)| r.owner == who && r.enabled).map(|(i, _)| ArrowListener::Relic(i)));
                let p = &self.players[who];
                for pile in [&p.hand[..], &p.draw[..], &p.discard[..], &p.exhaust[..], &p.play[..]] {
                    listeners.extend(pile.iter().copied().map(ArrowListener::Card));
                }
            }
        }
        for listener in listeners {
            match listener {
                ArrowListener::Power(p) => super::powers::arrow_event(self, p, event),
                ArrowListener::Relic(r) => crate::relics::fool_0113::arrow_event(self, r, event),
                ArrowListener::Card(k) => {
                    let owner = self.cards[k as usize].owner;
                    match event {
                        ArrowEvent::Shot { owner: shooter, slot: Some(_), .. }
                            if owner == shooter && self.cards[k as usize].id == CardId::WhistlingArrows
                                && self.card_pile(k) == PileKind::Discard => {
                            self.move_card_to_pile(k, PileKind::Hand, PilePos::Bottom);
                        }
                        ArrowEvent::Dislodged { owner: applier, source: Some(source), .. }
                            if owner == applier && k == source && self.cards[k as usize].id == CardId::EpicRetrieval => {
                            if !self.is_over_or_ending() {
                                self.players[owner].energy += stat(self, k, "energy", 3, 4);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum ArrowEvent {
    Shot { owner: CId, slot: Option<usize>, source: Option<KRef> },
    Impaled { owner: CId, slot: usize, target: CId, source: Option<KRef> },
    Dislodged { owner: CId, slot: usize, target: CId, source: Option<KRef> },
}

enum ArrowListener { Power(PRef), Relic(usize), Card(KRef) }
