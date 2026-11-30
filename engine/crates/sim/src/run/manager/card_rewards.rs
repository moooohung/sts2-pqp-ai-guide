//! Card factory, rarity rolls and modifiers for generated reward options.

use super::*;
use crate::run::{card_pools, events, reward_modifiers};

impl RunManager {
    pub(super) fn roll_card_rarity(&mut self, context: RoomType) -> CardRarity {
        let offset = if context == RoomType::Boss {
            0.0
        } else {
            self.card_rarity_offset
        };
        let (uncommon, rare) = self.card_rarity_thresholds(context);
        // C# CardRarityOdds compares float32 values.
        let roll = self.run_ctx_mut().rngs.rewards.next_float(1.0) as f32;
        let rare_threshold = rare + offset;
        let result = if roll < rare_threshold {
            CardRarity::Rare
        } else if roll < uncommon + rare_threshold {
            CardRarity::Uncommon
        } else {
            CardRarity::Common
        };
        // Encounter-source rolls update the future encounter rarity offset.
        if result == CardRarity::Rare {
            self.card_rarity_offset = -0.05;
        } else {
            self.card_rarity_offset = (self.card_rarity_offset
                + if self.options.ascension >= 7 { 0.005 } else { 0.01 }).min(0.40);
        }
        result
    }

    pub(super) fn card_rarity_thresholds(&self, context: RoomType) -> (f32, f32) {
        if context == RoomType::Boss {
            (0.0, 1.0)
        } else if context == RoomType::Elite {
            if self.options.ascension >= 7 {
                (0.40, 0.05)
            } else {
                (0.40, 0.10)
            }
        } else if self.options.ascension >= 7 {
            (0.37, 0.0149)
        } else {
            (0.37, 0.03)
        }
    }

    pub(super) fn reward_card_pool(&self, character: crate::character::CardPool) -> Result<Vec<CardId>, &'static str> {
        let mut pool = card_pools::cards(character, self.is_multiplayer())
            .map_err(|_| "card reward: unsupported character pool")?;
        // C# PrismaticGem.ModifyCardRewardCreationOptions unions unlocked pools.
        if character != crate::character::CardPool::Colorless && self.run_ctx().owned_relics(crate::combat::PLAYER)
            .any(|r| r.id == RelicId::PrismaticGem && r.enabled) {
            pool.clear();
            for character in orobas::CHARACTERS {
                pool.extend(card_pools::cards(character.into(), self.is_multiplayer())?);
            }
        }
        Ok(pool)
    }

    pub(super) fn generate_reward_card(&mut self, rarity: CardRarity, chosen: &ArrayVec<CardId, 3>) -> Option<Card> {
        let mut pool = match self.reward_card_pool(self.character.into()) {
            Ok(pool) => pool, Err(reason) => { self.unported = Some(reason); return None; }
        };
        if let Err(reason) = self.add_dingy_rug_reward_pool(&mut pool, true) {
            self.unported = Some(reason); return None;
        }
        let candidates: Vec<CardId> = pool.into_iter()
            .filter(|id| card_info(*id, false).is_some_and(|info| info.rarity == rarity))
            .filter(|id| !chosen.contains(id))
            .collect();
        if candidates.is_empty() {
            self.unported = Some("card reward: empty eligible pool");
            return None;
        }
        let i = self
            .run_ctx_mut()
            .rngs
            .rewards
            .choice_index(candidates.len());
        let id = candidates[i];
        let upgrade_roll = self.run_ctx_mut().rngs.rewards.next_float(1.0);
        let scaling = if self.options.ascension >= 7 {
            0.125
        } else {
            0.25
        };
        let odds = if rarity == CardRarity::Rare {
            0.0
        } else {
            self.current_act as f64 * scaling
        };
        let upgraded = upgrade_roll <= odds;
        let iid = self.run_ctx_mut().new_card_id();
        let card = Card::from_factory(id, upgraded, iid);
        if card.is_none() {
            self.unported = Some("card reward: missing factory");
        }
        card
    }

    // sim_r1_events: CardReward generation with generation_context=None.
    pub(super) fn roll_base_card_rarity(&mut self) -> CardRarity {
        self.roll_other_card_rarity(RoomType::Monster)
    }

    pub(super) fn roll_other_card_rarity(&mut self, odds: RoomType) -> CardRarity {
        let roll = self.run_ctx_mut().rngs.rewards.next_float(1.0) as f32;
        let (uncommon, rare) = self.card_rarity_thresholds(odds);
        if roll < rare {
            CardRarity::Rare
        } else if roll < uncommon + rare {
            CardRarity::Uncommon
        } else {
            CardRarity::Common
        }
    }

    pub(super) fn generate_noncombat_card(
        &mut self,
        character: crate::character::CardPool,
        rarity: CardRarity,
        chosen: &[CardId],
        roll_upgrade: bool,
    ) -> Result<Card, &'static str> {
        let pool = card_pools::cards(character, self.is_multiplayer())?;
        self.generate_card_from_pool(&pool, rarity, chosen, roll_upgrade)
    }

    pub(super) fn generate_filtered_noncombat_card(
        &mut self,
        kind: Option<CardType>,
        cost: Option<i32>,
        costs_x: Option<bool>,
    ) -> Result<Card, &'static str> {
        let character = self.character;
        let multiplayer = self.is_multiplayer();
        let ascension = self.options.ascension;
        let id = events::infested_automaton::draw(character, multiplayer, ascension,
            &mut self.run_ctx_mut().rngs.rewards, kind, cost, costs_x)?;
        let iid = self.run_ctx_mut().new_card_id();
        let mut card = Card::from_factory(id, false, iid).ok_or("card factory missing")?;
        self.apply_card_reward_relic_hooks_slice(std::slice::from_mut(&mut card), false);
        Ok(card)
    }

    pub(super) fn make_crystal_sphere_card_reward(
        &mut self,
        event_rng: &mut Rng,
        rarity: CardRarity,
    ) -> Result<RewardItem, &'static str> {
        let mut pool = self.reward_card_pool(self.character.into())?;
        self.add_dingy_rug_reward_pool(&mut pool, true)?;
        let mut chosen = Vec::new();
        let mut cards = ArrayVec::<Card, 4>::new();
        for _ in 0..3 {
            let candidates: Vec<CardId> = pool
                .iter()
                .copied()
                .filter(|id| !chosen.contains(id))
                .filter(|id| card_info(*id, false).is_some_and(|info| {
                    info.rarity == rarity
                        && !matches!(info.rarity, CardRarity::Basic | CardRarity::Ancient)
                }))
                .collect();
            if candidates.is_empty() {
                return Err("crystal sphere card reward pool exhausted");
            }
            let id = candidates[event_rng.choice_index(candidates.len())];
            chosen.push(id);
            let roll = event_rng.next_float(1.0);
            let scaling = if self.options.ascension >= 7 { 0.125 } else { 0.25 };
            let upgraded = roll <= if rarity == CardRarity::Rare {
                0.0
            } else {
                self.current_act as f64 * scaling
            };
            let iid = self.run_ctx_mut().new_card_id();
            cards.push(Card::from_factory(id, upgraded, iid).ok_or("card factory missing")?);
        }
        self.apply_card_reward_relic_hooks(&mut cards, true);
        Ok(RewardItem {
            kind: RewardItemKind::Card {
                cards,
                closed: false,
                reroll: Some(CardRewardRerollOptions::CrystalSphere(rarity)),
                progress: Default::default(),
            },
            consumed: false,
            skippable: true,
            skip_completes: false,
            add_injury_after: false,
            neows_bones_final: false,
        })
    }

    pub(in crate::run) fn generate_card_from_pool(&mut self, pool: &[CardId], rarity: CardRarity,
        chosen: &[CardId], roll_upgrade: bool) -> Result<Card, &'static str> {
        let mut rarity = rarity;
        let initial_rarity = rarity;
        // C# CardFactory.GetNextAllowedRarity: promote unavailable rarities,
        // wrapping through the reward rarities. Colorless has no Common cards.
        let candidates = loop {
            let candidates: Vec<CardId> = pool
            .iter()
            .copied()
            .filter(|id| !chosen.contains(id))
            .filter(|id| card_info(*id, false).is_some_and(|info| info.rarity == rarity))
            .collect();
            if !candidates.is_empty() { break candidates; }
            rarity = match rarity {
                CardRarity::Common => CardRarity::Uncommon,
                CardRarity::Uncommon => CardRarity::Rare,
                CardRarity::Rare => CardRarity::Common,
                _ => return Err("unsupported reward rarity"),
            };
            if rarity == initial_rarity { return Err("card pool exhausted"); }
        };
        let id = {
            let run = self.run_ctx_mut();
            candidates[run.rngs.rewards.choice_index(candidates.len())]
        };
        let upgraded = if roll_upgrade {
            let roll = self.run_ctx_mut().rngs.rewards.next_float(1.0);
            let scaling = if self.options.ascension >= 7 {
                0.125
            } else {
                0.25
            };
            // C# CardFactory.RollForUpgrade consumes the roll for every rarity,
            // but only non-Rare cards receive act scaling.
            roll <= if rarity == CardRarity::Rare { 0.0 } else { self.current_act as f64 * scaling }
        } else {
            false
        };
        let iid = self.run_ctx_mut().new_card_id();
        Card::from_factory(id, upgraded, iid).ok_or("card factory missing")
    }

    pub(super) fn make_noncombat_card_reward(
        &mut self,
        count: usize,
        character: crate::character::CardPool,
        forced_rarity: Option<CardRarity>,
        roll_upgrade: bool,
        skip_completes: bool,
        add_injury_after: bool,
    ) -> Result<RewardItem, &'static str> {
        self.make_noncombat_card_reward_with_pool_modifications(
            count,
            character,
            forced_rarity,
            roll_upgrade,
            skip_completes,
            add_injury_after,
            true,
        )
    }

    pub(super) fn make_noncombat_card_reward_with_pool_modifications(
        &mut self,
        count: usize,
        character: crate::character::CardPool,
        forced_rarity: Option<CardRarity>,
        roll_upgrade: bool,
        skip_completes: bool,
        add_injury_after: bool,
        modify_pool: bool,
    ) -> Result<RewardItem, &'static str> {
        let mut cards = ArrayVec::<Card, 4>::new();
        let mut chosen = Vec::new();
        // PrismaticGem.cs tests IsCardReward, not Source == Encounter.
        // This method constructs actual CardRewards; choose-a-card grids use
        // the separate unmodified-pool generation path.
        let pool = if modify_pool {
            self.reward_card_pool(character)?
        } else {
            card_pools::cards(character, self.is_multiplayer())?
        };
        for _ in 0..count.min(3) {
            let rarity = forced_rarity.unwrap_or_else(|| self.roll_base_card_rarity());
            let card = self.generate_card_from_pool(&pool, rarity, &chosen, roll_upgrade)?;
            chosen.push(card.id);
            cards.push(card);
        }
        self.apply_card_reward_relic_hooks(&mut cards, true);
        Ok(RewardItem {
            kind: RewardItemKind::Card {
                cards,
                closed: false,
                reroll: Some(CardRewardRerollOptions::Noncombat {
                    character: character.to_owned(), count: count.min(3),
                    rarity: forced_rarity, roll_upgrade, modify_pool,
                }),
                progress: Default::default(),
            },
            consumed: false,
            skippable: true,
            skip_completes,
            add_injury_after,
            neows_bones_final: false,
        })
    }

    pub(super) fn add_dingy_rug_reward_pool(&self, pool: &mut Vec<CardId>, is_card_reward: bool) -> Result<(), &'static str> {
        // DingyRug.cs:13-27: only Owner's IsCardReward creation options union
        // Colorless, before rarity filtering. Grids (Cheese/SeaGlass/Tablet)
        // lack that flag; GlassEye and its retained reroll options have it.
        if is_card_reward && self.run_ctx().has_owned_relic(crate::combat::PLAYER, RelicId::DingyRug) {
            for id in card_pools::cards(CardPool::Colorless, self.is_multiplayer())? {
                if !pool.contains(&id) { pool.push(id); }
            }
        }
        Ok(())
    }

    pub(super) fn generate_uniform_cards(
        &mut self,
        count: usize,
        character: crate::character::CardPool,
        rarity: CardRarity,
        probe_candidates: bool,
        is_card_reward: bool,
    ) -> Result<Vec<Card>, &'static str> {
        self.generate_filtered_uniform_cards(count, character, rarity, probe_candidates,
            is_card_reward, None, true)
    }

    pub(super) fn generate_filtered_uniform_cards(
        &mut self, count: usize, character: crate::character::CardPool, rarity: CardRarity,
        probe_candidates: bool, is_card_reward: bool, kind: Option<CardType>, modify_pool: bool,
    ) -> Result<Vec<Card>, &'static str> {
        let mut pool = card_pools::cards(character, self.is_multiplayer())?;
        if modify_pool { self.add_dingy_rug_reward_pool(&mut pool, is_card_reward)?; }
        // r7 generate_uniform_noncombat_cards first instantiates every candidate
        // while applying instance-level filters, then instantiates each selected
        // card again. Those throw-away factories still consume global card ids.
        let mut available = Vec::new();
        for id in pool {
            if !card_info(id, false).is_some_and(|info| info.rarity == rarity
                && kind.is_none_or(|kind| info.card_type == kind)) {
                continue;
            }
            // Only r7's legacy generate_uniform_noncombat_cards (Hefty Tablet)
            // instantiates filtered candidates. CardRewardGenerationOptions uses
            // canonical card_metadata instead; Cheese/SeaGlass/GlassEye do not
            // allocate those throw-away identities.
            let iid = if probe_candidates { self.run_ctx_mut().new_card_id() } else { 0 };
            let Some(card) = Card::from_factory(id, false, iid) else {
                continue;
            };
            if matches!(card.rarity, CardRarity::Basic | CardRarity::Ancient) {
                continue;
            }
            available.push(id);
        }
        let mut cards = Vec::new();
        for _ in 0..count {
            if available.is_empty() {
                break;
            }
            let pick = {
                let run = self.run_ctx_mut();
                run.rngs.rewards.choice_index(available.len())
            };
            let id = available.remove(pick);
            let iid = self.run_ctx_mut().new_card_id();
            let card = Card::from_factory(id, false, iid).ok_or("card factory missing")?;
            cards.push(card);
        }
        Ok(cards)
    }

    pub(super) fn make_uniform_card_reward(
        &mut self,
        count: usize,
        character: crate::character::CardPool,
        rarity: CardRarity,
        skip_completes: bool,
        add_injury_after: bool,
    ) -> Result<RewardItem, &'static str> {
        let mut cards: ArrayVec<Card, 4> = self.generate_uniform_cards(count.min(3), character, rarity, true, false)?
            .into_iter().collect();
        self.apply_card_reward_relic_hooks(&mut cards, false);
        Ok(RewardItem {
            kind: RewardItemKind::Card {
                cards,
                closed: false,
                // HeftyTablet uses CardSelectCmd.FromChooseACardScreen, not CardReward.
                reroll: None,
                progress: Default::default(),
            },
            consumed: false,
            skippable: true,
            skip_completes,
            add_injury_after,
            neows_bones_final: false,
        })
    }

    pub(super) fn local_d_g_card_modifier(relic: &Relic) -> bool {
        // These C# D-G modifiers explicitly guard player/card.Owner == Owner.
        // This run manager's deck and reward list belong only to seat zero.
        !matches!(relic.id, RelicId::FrozenEgg | RelicId::FresnelLens
            | RelicId::Glitter | RelicId::DingyRug | RelicId::Driftwood)
            || relic.owner == crate::combat::PLAYER
    }

    pub(super) fn modify_card_being_added(&mut self, card: &mut Card) -> Result<(), &'static str> {
        // C# FrozenEgg/MoltenEgg/ToxicEgg.TryModifyCardBeingAddedToDeck and
        // TryModifyCardRewardOptionsLate share their upgrade predicate;
        // FresnelLens uses Nimble.CanEnchant. C# RunState.CloneCard creates a
        // new mutable card via ClonePreservingMutability + AddCard.
        let relics: Vec<_> = self.run_ctx().owned_relics(card.owner)
            .filter(|r| r.enabled).map(|r| r.id).collect();
        for relic in relics {
            self.modify_card_for_relic(card, relic)?;
        }
        Ok(())
    }

    pub(super) fn modify_card_for_relic(&mut self, card: &mut Card, relic: RelicId) -> Result<(), &'static str> {
        Self::modify_inventory_card(self.run_ctx_mut(), card, relic)
    }

    /// Shared by solo and owner-isolated multiplayer inventory acquisition.
    pub(in crate::run) fn modify_inventory_card(run: &mut RunCtx, card: &mut Card, relic: RelicId) -> Result<(), &'static str> {
            // MoltenEgg has no pickup hook. Its deck/reward modifier must
            // still never let a teammate's egg upgrade the local run's cards.
            if relic == RelicId::MoltenEgg && !run.relics.iter()
                .any(|r| r.id == relic && r.enabled && r.owner == card.owner) {
                return Ok(());
            }
            let egg = matches!((relic, card.card_type),
                (RelicId::FrozenEgg, CardType::Power) |
                (RelicId::MoltenEgg, CardType::Attack) |
                (RelicId::ToxicEgg, CardType::Skill));
            if egg && !card.upgraded {
                let enchantments = card.enchantments.clone();
                let owner = card.owner;
                shop::upgrade_template(run, card);
                card.owner = owner;
                for (name, amount) in enchantments {
                    if !crate::card::enchant::apply_static_enchantment(card, name, amount) {
                        return Err("unsupported upgrade enchantment");
                    }
                }
            }
            if relic == RelicId::FresnelLens && Self::event_can_enchant(card, "Nimble") {
                if !crate::card::enchant::apply_static_enchantment(card, "Nimble", 2) {
                    return Err("unsupported Fresnel Lens enchantment");
                }
            }
        Ok(())
    }

    pub(super) fn apply_encounter_reward_relic_hooks(&mut self, cards: &mut ArrayVec<Card, 4>, odds: RoomType) {
        // LastingCandy.TryModifyCardRewardOptions is early, before all Late
        // modifiers, independent of inventory order. Other-source rewards and
        // noncombat Encounter rewards (Dream Catcher) must not activate it.
        if matches!(self.run_ctx().room_type, RoomType::Monster | RoomType::Elite | RoomType::Boss)
            && self.run_ctx().owned_relics(crate::combat::PLAYER)
                .any(|r| r.enabled && r.id == RelicId::LastingCandy && r.counter > 0 && r.counter % 2 == 1)
        {
            let result = (|| {
                let pool = self.reward_card_pool(self.character.into())?;
                let powers: Vec<_> = pool.into_iter().filter(|id|
                    card_info(*id, false).is_some_and(|c| c.card_type == CardType::Power)).collect();
                let fresh: Vec<_> = powers.iter().copied().filter(|id|
                    cards.iter().all(|card| card.id != *id)).collect();
                let candidates = if fresh.is_empty() { &powers } else { &fresh };
                if !candidates.is_empty() {
                    let rarity = self.roll_other_card_rarity(odds);
                    // NoModifyHooks / NoCardPoolModifications: the retained pool
                    // is already resolved; do not run hooks a second time.
                    cards.push(self.generate_card_from_pool(candidates, rarity, &[], true)?);
                }
                Ok::<_, &'static str>(())
            })();
            if let Err(reason) = result { self.unported = Some(reason); return; }
        }
        self.apply_card_reward_relic_hooks(cards, true);
    }

    pub(super) fn apply_card_reward_relic_hooks(&mut self, cards: &mut ArrayVec<Card, 4>, is_card_reward: bool) {
        self.apply_card_reward_relic_hooks_slice(cards.as_mut_slice(), is_card_reward);
    }

    pub(super) fn apply_card_reward_relic_hooks_slice(&mut self, cards: &mut [Card], is_card_reward: bool) {
        self.apply_card_reward_relic_hooks_of(cards, is_card_reward, None);
    }

    /// `only`: one inventory relic, as CardReward.OnRelicObtained invokes it.
    pub(super) fn apply_card_reward_relic_hooks_of(&mut self, cards: &mut [Card], is_card_reward: bool, only: Option<usize>) {
        let run=self.run_ctx_mut();
        let mut relics=std::mem::take(&mut run.relics);
        let mut next_id=run.next_card_id;
        let room=run.room_type;
        let mut rewards=run.rngs.rewards.clone();
        let scope=match only { Some(index) => &mut relics[index..=index], None => &mut relics[..] };
        let result=reward_modifiers::apply(scope,cards,crate::combat::PLAYER,Some(room),
            is_card_reward,&mut next_id,&mut rewards,|card,next_id| {
                run.next_card_id=*next_id;
                let owner=card.owner;
                let enchantments=card.enchantments.clone();
                shop::upgrade_template(run,card);card.owner=owner;
                for (name,amount) in enchantments {
                    if !crate::card::enchant::apply_static_enchantment(card,name,amount) {
                        return Err("unsupported reward upgrade enchantment");
                    }
                }
                *next_id=run.next_card_id;Ok(())
            });
        run.next_card_id=next_id;run.relics=relics;run.rngs.rewards=rewards;
        if let Err(reason)=result {self.unported=Some(reason);}
    }

    /// WaterfallOfObviousSecrets.Negotiate: CardFactory.CreateForReward with
    /// the owner's pool, Uniform odds, Rare filter, NoUpgradeRoll, Source Other
    /// (no IsCardReward pool hooks), then reward-option modifiers; deck add.
    pub(in crate::run) fn add_negotiated_rare_card(&mut self) -> Result<(), &'static str> {
        let mut cards = self.generate_uniform_cards(1, self.character.into(), CardRarity::Rare, false, false)?;
        self.apply_card_reward_relic_hooks_slice(&mut cards, false);
        match cards.pop() { Some(card) => self.add_card_instance_to_deck(card), None => Ok(()) }
    }
}
