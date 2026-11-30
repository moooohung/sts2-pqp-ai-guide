//! r7 combat card generation: `cards/factory.py` `create_character_cards` /
//! `create_cards_from_ids` and `core/combat.py` `_add_generated_card_to_combat`.
use crate::character::Character;

use crate::card::{CId, Card, KRef};
use crate::combat::{Combat, PileKind, PilePos, MAX_HAND_SIZE};
use crate::hooks::Ev;
use crate::tables::*;
use arrayvec::ArrayVec;
use smallvec::SmallVec;
#[cfg(test)]
#[path = "metamorphosis_tests.rs"]
mod metamorphosis_tests;

#[cfg(test)]
mod distinct_sampling_tests {
    use super::*;

    /// CardFactory.GetDistinctForCombat -> TakeRandom -> UnstableShuffle
    /// consumes one parent seed even for an empty pool or Take(0).
    #[test]
    fn empty_and_zero_count_distinct_samples_consume_one_parent_seed_for_each_owner() {
        for owner in 0..2 {
            for (pool,count) in [(&[][..],3),(&[CardId::Bash][..],0),(&[][..],0)] {
                let run=crate::run::RunManager::new(1,crate::run::RunOptions::default()).run_ctx().clone();
                let mut combat=Combat::new(run,1);
                combat.add_player(80,80,3,0,&[]);
                let mut expected=combat.run.rngs.combat_card_generation.clone();
                expected.next_unsigned_long_raw();
                let before=combat.cards.len();
                let generated=combat.generate_pool_cards(owner,pool,count,true);
                assert!(generated.is_empty());
                assert_eq!(combat.cards.len(),before);
                assert_eq!(combat.run.rngs.combat_card_generation,expected);
            }
        }
    }
}

#[cfg(test)]
mod bing_bong_tests {
    use super::*;
    use crate::{relic::Relic,run::{RunManager,RunOptions}};
    #[test]
    fn every_uncloned_deck_entry_is_cloned_once_and_its_clone_is_not() {
        // BingBong.cs (0.113.0): `clonedBy == null` is the only guard; _cardsToSkip is gone.
        let mut run=RunManager::new(7,RunOptions::default()).run_ctx().clone();
        run.deck.clear();run.relics.clear();run.gold=0;run.total_floor=5;
        for id in [RelicId::LuckyFysh,RelicId::BingBong,RelicId::BookOfFiveRings] {
            run.relics.push(Relic::new(id));
        }
        let card=Card::from_factory(CardId::Bash,false,run.new_card_id()).unwrap();
        run.deck.push(card);run.after_run_deck_entry(0);
        assert_eq!(run.deck.len(),2);
        assert_eq!(run.gold,30);
        assert_eq!(run.relics[2].counter,2);
        assert_ne!(run.deck[0].instance_id,run.deck[1].instance_id);
        assert_eq!(run.deck[1].floor_added_to_deck,Some(5));
        // A former clone entering the Deck again is an ordinary entry.
        let removed=run.remove_run_deck_card(1);
        run.deck.push(removed);run.after_run_deck_entry(1);
        assert_eq!(run.deck.len(),3);
        run.relics[1].owner=1;
        run.after_run_deck_entry(0);
        assert_eq!(run.deck.len(),3);
    }
}

#[cfg(test)]
mod dampen_tests {
    use super::*;
    use crate::run::{RunManager,RunOptions};
    #[test]
    fn dampen_removes_every_dingy_dagger_level_and_restores_each_one() {
        let mut run=RunManager::new(7,RunOptions::default()).run_ctx().clone();
        let mut dagger=Card::from_factory(CardId::DingyDagger,true,run.new_card_id()).unwrap();
        assert!(dagger.repeat_upgrade()&&dagger.repeat_upgrade());
        let base=Card::from_factory(CardId::DingyDagger,false,0).unwrap();
        run.deck=vec![dagger.clone()];
        let mut c=Combat::new(run,1);
        let k=c.players[0].starting_deck[0];
        c.players[0].draw.push(k);
        assert_eq!(c.cards[k as usize].id,CardId::DingyDagger);
        c.apply_power_to(0,PowerId::Dampen,1,None);
        let card=&c.cards[k as usize];
        assert_eq!((card.current_upgrade_level(),card.damage),(0,base.damage));
        let p=c.find_power(0,PowerId::Dampen).unwrap();
        c.remove_power(0,p);
        let card=&c.cards[k as usize];
        assert_eq!((card.current_upgrade_level(),card.damage),(3,dagger.damage));
    }
}

impl crate::combat::RunCtx {
    /// PlayerCmd.cs:107-132; BowlerHat.cs:25-31 / Ectoplasm.cs:18-24.
    pub(crate) fn gain_run_gold(&mut self, amount: i32) -> i32 {
        self.gain_run_gold_for(crate::combat::PLAYER, amount)
    }

    fn gain_run_gold_for(&mut self, owner: CId, amount: i32) -> i32 {
        let mut amount = amount.max(0) as f64;
        for relic in self.owned_relics(owner).filter(|r| r.enabled) {
            match relic.id {
                RelicId::BowlerHat => amount *= 1.25,
                RelicId::Ectoplasm => amount = 0.0,
                _ => {}
            }
        }
        let gold = amount as i32;
        self.gold += gold;
        // PlayerCmd.GainGold returns before AfterGoldGained when modified
        // amount is zero. DragonFruit.cs:22 applies to its owner only.
        if amount>0.0{
            let count=self.owned_relics(owner).filter(|r|r.enabled&&r.id==RelicId::DragonFruit).count() as i32;
            self.max_hp+=count;self.hp=(self.hp+count).min(self.max_hp);
        }
        gold
    }

    /// AfterCardChangedPiles for an already inserted deck card.
    /// LuckyFysh.cs:24-31; DarkstonePeriapt.AfterCardChangedPiles.
    pub(crate) fn after_run_deck_entry(&mut self, index: usize) {
        self.after_run_deck_entry_for(crate::combat::PLAYER, index);
    }

    pub(crate) fn after_run_deck_entry_for(&mut self, owner: CId, index: usize) {
        self.after_run_deck_entry_with_origin(owner,index,false);
    }

    fn after_run_deck_entry_with_origin(&mut self, owner:CId,index:usize,cloned_by:bool) {
        let is_curse = self.deck[index].card_type == CardType::Curse;
        let is_owners_card = self.deck[index].owner == owner;
        let relics: Vec<_> = self.relics.iter().enumerate()
            .filter(|(_,r)|r.owner==owner&&r.enabled).map(|(i,r)|(i,r.id)).collect();
        for (_,relic) in relics {
            if relic == RelicId::LuckyFysh {
                self.gain_run_gold_for(owner, 15);
            } else if relic == RelicId::DarkstonePeriapt && is_curse {
                self.max_hp += 6;
                self.hp = (self.hp + 6).min(self.max_hp);
            } else if relic == RelicId::BookOfFiveRings && is_owners_card && self.hp > 0 {
                // BookOfFiveRings.cs:77-91: living Owner's fifth Deck entry
                // increments the persistent CardsAdded counter and heals 20.
                // Frozen relics/common.py:539-563 uses the same threshold/heal.
                let heal = {
                    let relic = self.owned_relics_mut(owner)
                        .find(|r| r.id == RelicId::BookOfFiveRings && r.enabled).unwrap();
                    relic.counter += 1;
                    relic.counter % 5 == 0
                };
                if heal { self.hp = (self.hp + 20).min(self.max_hp); }
            } else if relic==RelicId::BingBong && is_owners_card && !cloned_by {
                let mut clone=self.deck[index].clone();
                clone.instance_id=self.new_card_id();
                clone.floor_added_to_deck=Some(self.total_floor);
                self.deck.push(clone);
                self.after_run_deck_entry_with_origin(owner,self.deck.len()-1,true);
            }
        }
    }

    pub(crate) fn remove_run_deck_card(&mut self,index:usize)->Card {
        crate::relic::remove_deck_object(&mut self.deck,&mut self.relics,index)
    }

    pub(crate) fn retain_run_deck_cards(&mut self,predicate:impl FnMut(&Card)->bool) {
        crate::relic::retain_deck_objects(&mut self.deck,&mut self.relics,predicate);
    }

    /// `is_card_upgradable(card)` (r7 cards/base.py): builds the upgraded template, so a
    /// non-upgraded card consumes an instance id.
    pub fn is_deck_card_upgradable(&mut self, i: usize) -> bool {
        let c = &self.deck[i];
        if c.upgraded {
            // CardModel.IsUpgradable; DingyDagger.cs overrides MaxUpgradeLevel.
            return c.current_upgrade_level() < Card::max_upgrade_level(c.id);
        }
        let id = c.id;
        self.new_card_id();
        Card::from_factory(id, true, 0).is_some_and(|u| u.upgraded)
    }

    /// `PlayerState.upgrade_card_instance(deck card)` (r7 run/run_state.py).
    pub fn upgrade_deck_card(&mut self, i: usize) {
        let card = &self.deck[i];
        if card.upgraded {
            // CardModel.UpgradeInternal on a repeatable card (DingyDagger.cs:78).
            self.deck[i].repeat_upgrade();
            return;
        }
        let (id, was_upgraded) = (card.id, card.upgraded);
        if self.ref_cache_miss(id, was_upgraded) {
            self.new_card_id();
        }
        let card = &self.deck[i];
        let reference = Card::from_factory(id, was_upgraded, 0);
        let mut dmg_bonus = 0;
        let mut block_bonus = 0;
        if let Some(r) = &reference {
            if SELF_MUTATING_DAMAGE.contains(&id) && let (Some(d), Some(rd)) = (card.damage, r.damage) {
                dmg_bonus = d - rd;
            }
            if SELF_MUTATING_BLOCK.contains(&id) && let Some(rb) = r.var(VarKey::Block).or(r.block) {
                block_bonus = card.var(VarKey::Block).unwrap_or(card.block.unwrap_or(0)) - rb;
            }
        }
        let iid = self.new_card_id();
        let Some(up) = Card::from_factory(id, true, iid) else { return };
        if !up.upgraded {
            return;
        }
        let c = &mut self.deck[i];
        if id == CardId::MadScience {
            c.upgraded = true;
            c.keywords |= crate::tables::KW_INNATE;
            return;
        }
        c.cost = up.cost;
        c.card_type = up.card_type;
        c.target = up.target;
        c.rarity = up.rarity;
        c.damage = up.damage;
        c.block = up.block;
        c.upgraded = true;
        let base=reference.as_ref().expect("upgrade canonical card");
        c.keywords=(c.keywords & !(base.keywords & !up.keywords)) | (up.keywords & !base.keywords);
        c.tags = up.tags;
        c.gen_combat = up.gen_combat;
        c.gen_modifiers = up.gen_modifiers;
        c.turn_end_in_hand = up.turn_end_in_hand;
        c.vars = up.vars;
        c.apply_canonical_energy_upgrade(base.original_cost,up.original_cost);
        c.x_cost = up.x_cost;
        c.star_cost = up.star_cost;
        if dmg_bonus != 0 {
            c.damage = Some(c.damage.unwrap_or(0) + dmg_bonus);
            if let Some(v) = c.vars.iter_mut().find(|(key, _)| *key == VarKey::Damage) {
                v.1 += dmg_bonus;
            }
        }
        if block_bonus != 0 {
            c.block = Some(c.block.unwrap_or(0) + block_bonus);
            if let Some(v) = c.vars.iter_mut().find(|(key, _)| *key == VarKey::Block) {
                v.1 += block_bonus;
            }
        }
    }
}

/// `eligible_character_cards(character, card_type, rarity, generation_context="combat")`.
pub fn character_pool(pool: crate::character::CardPool, multiplayer: bool, card_type: Option<CardType>, rarity: Option<CardRarity>) -> Option<&'static [CardId]> {
    CARD_POOLS.iter().find(|p| p.0 == pool && p.1 == multiplayer && p.2 == card_type && p.3 == rarity).map(|p| p.4)
}

/// The audited basic-Strike transformation list is the character's combat-eligible
/// pool in source order: Strike itself is Basic and cannot be generated.
pub(crate) fn character_combat_pool(character: Character, multiplayer: bool) -> Option<Vec<CardId>> {
    let strike = format!("STRIKE_{}", character.name());
    let &(_, _, names) = CSHARP_TRANSFORMS.iter()
        .find(|&&(mp, name, _)| mp == multiplayer && name == strike)?;
    names.iter().map(|&name| CardId::ALL.into_iter()
        .find(|id| card_info(*id, false).is_some_and(|info| info.entry == name))).collect()
}

impl Combat {
    /// CardFactory.GetDistinctForCombat over the all-unlocked owner's character pool.
    /// Audited basic-Strike transform options have exactly the same eligible set/order:
    /// common/uncommon/rare, combat-generatable, player-count filtered, with no original
    /// to remove (the basic Strike is already outside that set).
    pub fn generate_unlocked_owner_cards(&mut self, owner: CId, kind: Option<CardType>, count: usize) -> Vec<KRef> {
        self.generate_unlocked_owner_cards_filtered(owner, kind, 0, count)
    }

    pub(crate) fn generate_unlocked_zero_cost_owner_cards(&mut self, owner: CId, count: usize) -> Vec<KRef> {
        self.generate_unlocked_owner_cards_matching(owner,None,0,count,true,false)
    }

    pub(crate) fn generate_unlocked_ethereal_cards(&mut self, owner: CId, count: usize) -> Vec<KRef> {
        self.generate_unlocked_owner_cards_filtered(owner, None, KW_ETHEREAL, count)
    }

    fn generate_unlocked_owner_cards_filtered(&mut self, owner: CId, kind: Option<CardType>, keywords: u16, count: usize) -> Vec<KRef> {
        self.generate_unlocked_owner_cards_matching(owner,kind,keywords,count,false,true)
    }

    fn generate_unlocked_owner_cards_matching(&mut self, owner: CId, kind: Option<CardType>, keywords: u16, count: usize, zero_cost:bool, distinct:bool) -> Vec<KRef> {
        if self.run.all_cards_unlocked != Some(true) {
            self.unported("card generation requires explicit all-unlocked run configuration");
            return Vec::new();
        }
        let original = match self.players[owner].character {
            Some(Character::Ironclad) => "STRIKE_IRONCLAD", Some(Character::Silent) => "STRIKE_SILENT",
            Some(Character::Defect) => "STRIKE_DEFECT", Some(Character::Regent) => "STRIKE_REGENT",
            Some(Character::Necrobinder) => "STRIKE_NECROBINDER",
            Some(Character::Fool) => {
                // No audited STRIKE_FOOL list yet: the evaluated FoolCardPool combat pool
                // (FilterForCombat over GenerateAllCards in source order, player-count
                // filtered) has the shape of the audited STRIKE_* lists.
                let multiplayer = self.players.len() > 1;
                let Some(ids) = character_pool(crate::character::CardPool::Fool, multiplayer, None, None) else {
                    self.unported("Fool combat generation pool"); return Vec::new();
                };
                return self.generate_owner_candidates(owner, ids.to_vec(), kind, keywords, count, zero_cost, distinct);
            }
            None => { self.unported("card generation owner character"); return Vec::new(); }
        };
        self.generate_audited_pool(owner, original, kind, keywords, count,zero_cost,distinct)
    }

    /// CardFactory.GetDefaultTransformationOptions(Token) uses ColorlessCardPool;
    /// Soul itself is outside that pool, so the audited transform list is exactly
    /// the full combat-eligible colorless pool, including multiplayer-only cards.
    pub fn generate_unlocked_colorless_cards(&mut self, owner: CId, count: usize) -> Vec<KRef> {
        if self.run.all_cards_unlocked != Some(true) {
            self.unported("card generation requires explicit all-unlocked run configuration");
            return Vec::new();
        }
        self.generate_audited_pool(owner, "SOUL", None, 0, count,false,true)
    }

    fn generate_audited_pool(&mut self, owner: CId, original: &str, kind: Option<CardType>, keywords: u16, count: usize, zero_cost:bool, distinct:bool) -> Vec<KRef> {
        let Some((_, _, names)) = CSHARP_TRANSFORMS.iter().find(|(mp, name, _)|
            *mp == (self.players.len() > 1) && *name == original) else {
            self.unported("audited owner combat generation pool"); return Vec::new();
        };
        let mut ids = Vec::new();
        for &name in *names {
            let Some(id) = CardId::ALL.into_iter().find(|id|
                id.name().strip_suffix("_CARD").unwrap_or(id.name()) == name) else {
                self.unported("owner generation candidate identity"); return Vec::new();
            };
            ids.push(id);
        }
        self.generate_owner_candidates(owner, ids, kind, keywords, count, zero_cost, distinct)
    }

    #[allow(clippy::too_many_arguments)]
    fn generate_owner_candidates(&mut self, owner: CId, mut ids: Vec<CardId>, kind: Option<CardType>, keywords: u16, count: usize, zero_cost: bool, distinct: bool) -> Vec<KRef> {
        ids.retain(|&id| kind.is_none_or(|kind| card_info(id, false).is_some_and(|info| info.card_type == kind))
            && (!zero_cost || card_info(id,false).is_some_and(|info|info.cost==0&&!info.x_cost))
            && (keywords == 0 || card_info(id, false).is_some_and(|info| info.keywords & keywords == keywords)));
        self.generate_pool_cards(owner, &ids, count, distinct).into_iter().collect()
    }
    /// Explicit C# Player.Character binding; never infer character from a cross-color deck.
    pub fn set_character_pool(&mut self, owner: CId, character: crate::character::Character) -> Result<(), &'static str> {
        self.players[owner].character_pool = Some(character.into());
        Ok(())
    }

    pub fn generate_owner_cards(&mut self, owner: CId, kind: CardType, count: usize, distinct: bool) -> SmallVec<[KRef; 10]> {
        self.generate_character_cards(owner, Some(kind), None, count, distinct)
    }

    /// Instantiate a factory card owned by `owner` in the arena (C# `CombatState.CreateCard(owner)`,
    /// r7 `create_card`), outside every pile.
    pub fn new_card(&mut self, owner: CId, id: CardId, upgraded: bool) -> Option<KRef> {
        let iid = self.run.new_card_id();
        let Some(mut card) = Card::from_factory(id, upgraded, iid) else {
            self.unported("card factory");
            return None;
        };
        card.owner = owner;
        if crate::card::has_unwired_card_hook(id) {
            self.unported("card hook");
        }
        let k = self.cards.len() as KRef;
        self.card_hook_mask |= CARD_HOOKS[id.index()];
        self.cards.push(card);
        Some(k)
    }

    /// `CardFactory.GetDistinctForCombat(owner, owner.Character.CardPool...)`; returns the
    /// new arena cards in the owner's character-pool order.
    pub fn generate_character_cards(&mut self, owner: CId, card_type: Option<CardType>, rarity: Option<CardRarity>,
                                    count: usize, distinct: bool) -> SmallVec<[KRef; 10]> {
        let Some(name) = self.players[owner].character_pool else {
            self.unported("owner character pool");
            return SmallVec::new();
        };
        let Some(character) = Character::ALL.into_iter().find(|&ch| crate::character::CardPool::from(ch) == name) else {
            self.unported("owner character pool");
            return SmallVec::new();
        };
        let Some(mut pool) = character_combat_pool(character, self.players.len() > 1) else {
            self.unported("owner character pool");
            return SmallVec::new();
        };
        pool.retain(|&id| card_info(id, false).is_some_and(|info|
            card_type.is_none_or(|kind| info.card_type == kind)
                && rarity.is_none_or(|rarity| info.rarity == rarity)));
        self.generate_pool_cards(owner, &pool, count, distinct)
    }

    /// r7 `create_cards_from_ids(ids, combat_card_generation_rng, count, distinct=...)`; the
    /// cards belong to `owner`.
    pub fn generate_pool_cards(&mut self, owner: CId, pool: &[CardId], count: usize,
                               distinct: bool) -> SmallVec<[KRef; 10]> {
        // fire: cards/factory.py create_cards_from_ids
        let mut out = SmallVec::new();
        let mut chosen: SmallVec<[CardId; 10]> = SmallVec::new();
        if distinct {
            // GetDistinctForCombat -> TakeRandom -> UnstableShuffle seeds a child
            // even for an empty pool or Take(0).
            let mut ids: ArrayVec<CardId, 256> = pool.iter().copied().collect();
            self.run.rngs.combat_card_generation.shuffle(&mut ids);
            chosen.extend(ids.into_iter().take(count));
        } else {
            if pool.is_empty() || count == 0 { return out; }
            for _ in 0..count {
                let i = self.run.rngs.combat_card_generation.choice_index(pool.len());
                chosen.push(pool[i]);
            }
        }
        for id in chosen {
            if let Some(k) = self.new_card(owner, id, false) {
                out.push(k);
            }
        }
        out
    }

    /// `_add_generated_card_to_combat(card, owner, pile, added_by_player, random/bottom)`: into
    /// the piles of the card's owner.
    pub fn add_generated_card(&mut self, k: KRef, pile: PileKind, pos: PilePos, added_by_player: bool) {
        let creator = added_by_player.then_some(self.cards[k as usize].owner);
        self.add_generated_card_by(k, pile, pos, creator);
    }

    /// CardPileCmd.AddGeneratedCardsToCombat carries a creator distinct from card.Owner.
    pub fn add_generated_card_by(&mut self, k: KRef, pile: PileKind, pos: PilePos, creator: Option<CId>) {
        let old_pile = self.card_pile(k);
        let added_by_player = creator.is_some();
        if self.is_over_or_ending() {
            return;
        }
        let owner = self.cards[k as usize].owner;
        self.hist.generated_combat += 1;
        self.hist.generated_by_player_combat += i32::from(added_by_player);
        if let Some(creator)=creator {self.hist.generated_by_creator[creator as usize]+=1;}
        match pile {
            PileKind::Hand if self.players[owner].hand.len() < MAX_HAND_SIZE => self.players[owner].hand.push(k),
            PileKind::Hand => self.players[owner].discard.push(k),
            PileKind::Draw => match pos {
                PilePos::Random => {
                    let i = self.run.rngs.shuffle.next_int(0, self.players[owner].draw.len() as i64) as usize;
                    self.players[owner].draw.insert(i, k);
                    self.players[owner].draw_known = Default::default();
                }
                PilePos::Bottom => self.put_on_draw(k, false, true),
                _ => self.put_on_draw(k, true, true),
            },
            PileKind::Discard => match pos {
                PilePos::Random => {
                    let i = self.run.rngs.shuffle.next_int(0, self.players[owner].discard.len() as i64) as usize;
                    self.players[owner].discard.insert(i, k);
                }
                _ => self.players[owner].discard.push(k),
            },
            _ => {
                self.unported("generated card pile");
                return;
            }
        }
        // _apply_card_after_card_entered_combat: power + relic listeners, then (non-clones) card
        // listeners, which the card-hook guard already rejects.
        self.fire(Hook::AfterCardEnteredCombat, Ev::Card(k), None);
        if !self.cards[k as usize].cv.is_clone && self.cards[k as usize].has_tag(CardTag::Shiv)
            && self.power_amount(owner, PowerId::PhantomBlades) > 0
        {
            // fire: core/combat.py:1340-1341
            self.cards[k as usize].keywords |= KW_RETAIN;
        }
        // fire: core/combat.py:1329-1345
        self.fire_card_after_card_entered_combat(k);
        if old_pile != self.card_pile(k) {
            self.fire_after_card_changed_piles(k, old_pile, None);
        }
        self.fire_after_card_generated_by(k, creator);
    }

    /// `fire_after_card_generated_for_combat`: powers, relics, then card listeners.
    pub fn fire_after_card_generated(&mut self, k: KRef, by_player: bool) {
        self.fire_after_card_generated_by(k, by_player.then_some(self.cards[k as usize].owner));
    }

    fn fire_after_card_generated_by(&mut self, k: KRef, creator: Option<CId>) {
        #[cfg(test)]
        self.hist.card_lifecycle.push(crate::piles::Lifecycle::Generated(k, creator,
            self.cards[k as usize].current_upgrade_level(), !self.cards[k as usize].enchantments.is_empty()));
        let by_player = creator.is_some();
        self.fire(Hook::AfterCardGeneratedForCombat, Ev::Generated { card: k, by_player, creator }, None);
        // Monster-model listeners (Aeonglass.AfterCardGeneratedForCombat).
        crate::content::monsters_act3::aeonglass_after_card_generated(self, k);
        self.fire_card_after_card_generated(k, creator);
    }

    /// `CombatState.upgrade_card`: re-read the upgraded factory card into this one. Like r7,
    /// building the upgraded template consumes a card instance id.
    pub fn upgrade_card(&mut self, k: KRef) {
        let card = &self.cards[k as usize];
        if self.is_over_or_ending() && !self.is_over {
            return;
        }
        if card.upgraded {
            // CardModel.UpgradeInternal on a repeatable card (DingyDagger.cs:78).
            self.cards[k as usize].repeat_upgrade();
            return;
        }
        let id = card.id;
        // capture_self_mutating_card_progress (r7 cards/base.py:73) reads the reference card
        // through an lru_cache; only a cache miss builds it (consuming an instance id).
        let was_upgraded = card.upgraded;
        if self.run.ref_cache_miss(id, was_upgraded) {
            self.run.new_card_id();
        }
        let card = &self.cards[k as usize];
        let reference = Card::from_factory(id, was_upgraded, 0);
        let mut dmg_bonus = 0;
        let mut block_bonus = 0;
        if let Some(r) = &reference {
            if SELF_MUTATING_DAMAGE.contains(&id) && let (Some(d), Some(rd)) = (card.damage, r.damage) {
                dmg_bonus = d - rd;
            }
            if SELF_MUTATING_BLOCK.contains(&id) {
                let rb = r.var(VarKey::Block).or(r.block);
                if let Some(rb) = rb {
                    block_bonus = card.var(VarKey::Block).unwrap_or(card.block.unwrap_or(0)) - rb;
                }
            }
        }
        let iid = self.run.new_card_id();
        let Some(up) = Card::from_factory(id, true, iid) else {
            return;
        };
        if !up.upgraded {
            return;
        }
        // CardModel.UpgradeInternal runs OnUpgrade in place: apply only the canonical
        // keyword additions/removals, preserving combat-applied keywords (e.g. Snap).
        let base_keywords = reference.as_ref().map_or(0, |base| base.keywords);
        let added_keywords = up.keywords & !base_keywords;
        let removed_keywords = base_keywords & !up.keywords;
        let c = &mut self.cards[k as usize];
        // C# MadScience.OnUpgrade only adds Innate. TinkerTimeType, TinkerTimeRider
        // and the instance's dynamic vars are saved event state, not canonical fields.
        if id == CardId::MadScience {
            #[cfg(feature = "selector-proof")]
            if c.block.is_none() && up.block.is_some() && up.block==c.var(VarKey::Block) {
                self.mad_science_upgrade_proof.push((c.instance_id,c.block,up.block));
            }
            c.upgraded = true;
            c.keywords |= KW_INNATE;
            return;
        }
        c.card_type = up.card_type;
        c.target = up.target;
        c.rarity = up.rarity;
        c.damage = up.damage;
        c.block = up.block;
        c.upgraded = true;
        c.keywords = (c.keywords & !removed_keywords) | added_keywords;
        c.tags = up.tags;
        c.gen_combat = up.gen_combat;
        c.gen_modifiers = up.gen_modifiers;
        c.turn_end_in_hand = up.turn_end_in_hand;
        c.vars = up.vars;
        c.x_cost = up.x_cost;
        c.star_cost = up.star_cost;
        c.apply_canonical_energy_upgrade(reference.as_ref().expect("upgrade canonical card").original_cost,up.original_cost);
        // restore_self_mutating_card_progress: increase_base_damage / increase_base_block.
        if dmg_bonus != 0 {
            c.damage = Some(c.damage.unwrap_or(0) + dmg_bonus);
            if let Some(v) = c.vars.iter_mut().find(|(key, _)| *key == VarKey::Damage) {
                v.1 += dmg_bonus;
            }
        }
        if block_bonus != 0 {
            c.block = Some(c.block.unwrap_or(0) + block_bonus);
            if let Some(v) = c.vars.iter_mut().find(|(key, _)| *key == VarKey::Block) {
                v.1 += block_bonus;
            }
        }
    }

    /// DampenPower's temporary downgrade. The card keeps its identity/combat vars/enchantments
    /// while its static upgraded fields are replaced by the base factory values.
    pub(crate) fn downgrade_card_for_dampen(&mut self, k: KRef, dampen: crate::creature::PRef) -> bool {
        if !self.cards[k as usize].upgraded {
            return false;
        }
        let id = self.cards[k as usize].id;
        let was_upgraded = true;
        if self.run.ref_cache_miss(id, was_upgraded) {
            self.run.new_card_id();
        }
        let reference = Card::from_factory(id, was_upgraded, 0);
        let mut dmg_bonus = 0;
        let mut block_bonus = 0;
        if let Some(r) = &reference {
            let card = &self.cards[k as usize];
            if SELF_MUTATING_DAMAGE.contains(&id)
                && let (Some(d), Some(rd)) = (card.damage, r.damage)
            {
                dmg_bonus = d - rd;
            }
            if SELF_MUTATING_BLOCK.contains(&id)
                && let Some(rb) = r.var(VarKey::Block).or(r.block)
            {
                block_bonus = card.var(VarKey::Block).unwrap_or(card.block.unwrap_or(0)) - rb;
            }
        }

        // r7 `create_card(id, upgraded=False)` allocates an instance even though Dampen copies
        // only its static values onto the existing combat card.
        self.run.new_card_id();
        let Some(base) = Card::from_factory(id, false, 0) else { return false };
        let c = &mut self.cards[k as usize];
        c.card_type = base.card_type;
        c.target = base.target;
        c.rarity = base.rarity;
        c.damage = base.damage;
        c.block = base.block;
        c.upgraded = false;
        // CardCmd.RemoveAllUpgrades (0.114.0) takes a repeatable card to level 0.
        c.cv.dampened_repeat_upgrades = std::mem::take(&mut c.repeat_upgrades);
        c.restore_keywords_after_downgrade(base.keywords);
        c.tags = base.tags;
        c.gen_combat = base.gen_combat;
        c.gen_modifiers = base.gen_modifiers;
        c.turn_end_in_hand = base.turn_end_in_hand;
        c.vars = base.vars;
        c.x_cost = base.x_cost;
        c.star_cost = base.star_cost;
        c.set_base_energy_cost(base.original_cost);
        if dmg_bonus != 0 {
            c.damage = Some(c.damage.unwrap_or(0) + dmg_bonus);
            if let Some(v) = c.vars.iter_mut().find(|(key, _)| *key == VarKey::Damage) {
                v.1 += dmg_bonus;
            }
        }
        if block_bonus != 0 {
            c.block = Some(c.block.unwrap_or(0) + block_bonus);
            if let Some(v) = c.vars.iter_mut().find(|(key, _)| *key == VarKey::Block) {
                v.1 += block_bonus;
            }
        }
        c.cv.dampened_by = Some(dampen);
        true
    }

    /// C# CardModel.SetToFreeThisTurn: energy expires at turn end OR play;
    /// the star override lasts through the turn (CardModel.cs:1017-1021).
    pub fn set_temporary_free_this_turn(&mut self, k: KRef) {
        let c = &mut self.cards[k as usize];
        c.set_energy_cost(0, crate::card::CostExpiry::TurnOrPlayed, false);
        c.cv.turn_star_cost_override = Some(0);
    }
}
