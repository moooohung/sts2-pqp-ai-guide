//! Combat reward population and end-of-combat listeners.

use super::*;
use crate::run::{event_vars, potion_pools};

impl RunManager {
    pub(super) fn roll_event_potion(&mut self) -> Option<PotionId> {
        let candidates = potion_pools::cards(self.character)?;
        if candidates.is_empty() {
            return None;
        }
        let index = self
            .run_ctx_mut()
            .rngs
            .rewards
            .choice_index(candidates.len());
        Some(candidates[index])
    }

    pub(super) fn roll_event_potion_rarity(&mut self, rarity: PotionRarity) -> Option<PotionId> {
        let candidates: Vec<PotionId> = potion_pools::cards(self.character)?
            .into_iter()
            .filter(|id| POTION_INFO[id.index()].rarity == rarity)
            .collect();
        if candidates.is_empty() {
            return None;
        }
        let index = self
            .run_ctx_mut()
            .rngs
            .rewards
            .choice_index(candidates.len());
        Some(candidates[index])
    }

    pub(super) fn roll_potion(&mut self) -> Option<PotionId> {
        self.roll_potion_with(|rngs| &mut rngs.rewards)
    }

    /// PotionFactory.CreateRandomPotionOutOfCombat(owner, rng): owner's
    /// character plus shared unlocked pools, rarity then item from `stream`.
    pub(super) fn roll_potion_with(&mut self, stream: fn(&mut RunRngs) -> &mut Rng) -> Option<PotionId> {
        let Some(pool) = potion_pools::cards(self.character) else {
            self.unported = Some("unsupported potion reward pool");
            return None;
        };
        let rarity = shop::roll_potion_rarity(stream(&mut self.run_ctx_mut().rngs));
        let candidates: ArrayVec<PotionId, 64> = pool.into_iter()
            .filter(|id| POTION_INFO[id.index()].rarity == rarity)
            .collect();
        if candidates.is_empty() {
            self.unported = Some("empty potion reward pool");
            return None;
        }
        let i = stream(&mut self.run_ctx_mut().rngs).choice_index(candidates.len());
        Some(candidates[i])
    }

    pub(super) fn generate_combat_rewards(&mut self, room: RoomType) {
        self.reward = RewardState::default();
        // Combat has already ended. Reward-generation hooks can fail closed,
        // but cannot leave the run in COMBAT (RewardsSet.Offer:119-161).
        self.phase = RunPhase::CardReward;
        if room == RoomType::Boss && self.current_act + 1 >= self.acts.len() {
            self.after_rewards();
            return;
        }
        let (mut low, mut high) = treasure::encounter_gold_bounds(room, self.options.ascension);
        let fake_merchant = !self.fake_merchant_loot.is_empty();
        if fake_merchant {
            // FakeMerchantEventEncounter overrides both gold bounds with 300;
            // GoldReward.Populate still consumes its single rewards-RNG draw.
            low = 300;
            high = 300;
        }

        // with_rewards_from_room rolls potion availability before populate() rolls gold.
        let force_potion=self.run_ctx().has_owned_relic(crate::combat::PLAYER,RelicId::WhiteBeastStatue);
        // PotionRewardOdds.Roll returns BEFORE RNG and odds adjustments when
        // WhiteBeastStatue.ShouldForcePotionReward applies.
        let potion_drop=if force_potion {true}else{
            let potion_roll = self.run_ctx_mut().rngs.rewards.next_float(1.0) as f32;
            let threshold = self.potion_reward_odds + if room == RoomType::Elite { 0.125 } else { 0.0 };
            let drop = potion_roll < threshold;
            if drop {self.potion_reward_odds-=0.10;}else{self.potion_reward_odds+=0.10;}
            drop
        };

        // C# GremlinMercNormal.CalculateGoldProportion / RewardsSet.WithRewardsFromRoom:
        // no GoldReward is constructed at zero proportion, so Populate consumes no RNG.
        let proportion = if room == RoomType::Monster {
            self.combat.as_ref().map_or(1.0, |c| c.gold_proportion())
        } else { 1.0 };
        if proportion > 0.0 {
            low = (low as f64 * proportion).round_ties_even() as i32;
            high = (high as f64 * proportion).round_ties_even() as i32;
            let gold = self.run_ctx_mut().rngs.rewards.next_int(low as i64, high as i64) as i32;
            self.offer_gold_reward(gold);
        }

        if potion_drop {
            let Some(potion) = self.roll_potion() else { return; };
            self.reward.items.push(RewardItem {
                kind: RewardItemKind::Potion(potion),
                consumed: false,
                skippable: true,
                skip_completes: true,
                add_injury_after: false,
                neows_bones_final: false,
            });
        }

        let card_item = self.reward.items.len();
        let Some(item) = self.make_nr_card_reward(Some(room)) else { return; };
        self.reward.items.push(item);
        if room == RoomType::Elite {
            // Frozen RewardsSet populates the relic after the card reward.
            let relic = self.pull_player_relic(None, false);
            self.reward.items.push(RewardItem {
                kind: RewardItemKind::Relic(relic),
                consumed: false,
                skippable: true,
                skip_completes: true,
                add_injury_after: false,
                neows_bones_final: false,
            });
        }
        // C# RewardsSet.GenerateWithoutOffering populates initial fixed Heist
        // GoldRewards too, before reward modifiers.
        // RewardsSet.WithRewardsFromRoom appends this player's extras, in room
        // emission order. Populate precedes reward modifiers and display sorting.
        if let Some(card)=self.lantern_key_reward.take() {
            // RewardsSet.WithRewardsFromRoom appends CombatRoom.ExtraRewards
            // AFTER the ordinary room rewards; it never replaces their RNG,
            // gold, potion/card rewards or subsequent modifiers.
            self.reward.items.push(RewardItem {
                kind:RewardItemKind::SpecialCard {owner:crate::combat::PLAYER,card},
                consumed:false,skippable:false,skip_completes:true,
                add_injury_after:false,neows_bones_final:false,
            });
        }
        if std::mem::take(&mut self.punch_off_combat) {
            self.append_punch_off_rewards();
            if self.unported.is_some() { return; }
        }
        for id in std::mem::take(&mut self.fake_merchant_loot) {
            // RewardsSet.WithRewardsFromRoom appends the event's already-bound
            // rug/stock rewards after the ordinary Monster reward set.
            self.reward.items.push(RewardItem { kind: RewardItemKind::Relic(id),
                consumed: false, skippable: true, skip_completes: true,
                add_injury_after: false, neows_bones_final: false });
        }
        self.append_combat_end_rewards();
        // WongosMysteryTicket.TryModifyRewards: three populated RelicRewards
        // after the fifth AfterCombatEnd, once only.
        let tickets: Vec<_> = self.run_ctx().relics.iter().enumerate()
            .filter_map(|(i,r)| (r.id == RelicId::WongosMysteryTicket
                && r.counter >= event_vars::welcome_to_wongos::MYSTERY_BOX_COMBAT_COUNT && !r.flag1).then_some(i))
            .collect();
        for i in tickets {
            for _ in 0..event_vars::welcome_to_wongos::MYSTERY_BOX_RELIC_COUNT {
                let id = self.pull_player_relic(None, false);
                self.reward.items.push(RewardItem { kind: RewardItemKind::Relic(id),
                    consumed: false, skippable: true, skip_completes: true,
                    add_injury_after: false, neows_bones_final: false });
            }
            self.run_ctx_mut().relics[i].flag1 = true;
            self.run_ctx_mut().relics[i].enabled = false;
        }
        self.run_ctx_mut().extra_gold_reward = 0;
        // AmethystAubergine.TryModifyRewards adds an already-populated fixed
        // GoldReward. RewardsSet.cs:109 does NOT Populate it again (no RNG).
        if !(room == RoomType::Boss && self.current_act + 1 >= self.acts.len()) {
            let count = self.run_ctx().owned_relics(crate::combat::PLAYER)
                .filter(|r| r.id == RelicId::AmethystAubergine && r.enabled).count();
            for _ in 0..count { self.offer_gold_reward(15); }
        }
        // LavaRock.cs:38-63: after the first act's boss, append two ordinary
        // RelicRewards, then persist HasTriggered and disable the relic.
        if room==RoomType::Boss && self.current_act==0 {
            let owners:Vec<_>=self.run_ctx().relics.iter().enumerate().filter_map(|(i,r)|
                (r.owner==crate::combat::PLAYER&&r.id==RelicId::LavaRock&&!r.flag1).then_some(i)).collect();
            for index in owners {
                for _ in 0..2 {
                    let relic=self.pull_player_relic(None,false);
                    self.reward.items.push(RewardItem{
                        kind:RewardItemKind::Relic(relic),consumed:false,skippable:true,
                        skip_completes:true,add_injury_after:false,neows_bones_final:false,
                    });
                }
                let relic=&mut self.run_ctx_mut().relics[index];
                relic.flag1=true;
                relic.enabled=false;
            }
        }
        if room == RoomType::Elite && self.run_ctx().owned_relics(crate::combat::PLAYER)
            .any(|r| r.id == RelicId::BlackStar && r.enabled)
        {
            // BlackStar.cs TryModifyRewards: one additional populated RelicReward
            // for Owner, only after Elite combat (never another seat's reward).
            let relic = self.pull_player_relic(None, false);
            self.reward.items.push(RewardItem {
                kind: RewardItemKind::Relic(relic), consumed: false, skippable: true,
                skip_completes: true, add_injury_after: false, neows_bones_final: false,
            });
        }
        if room == RoomType::Elite && self.run_ctx().owned_relics(crate::combat::PLAYER)
            .any(|r| r.id == RelicId::WhiteStar && r.enabled)
        {
            // C# WhiteStar.TryModifyRewards: additional boss-rarity CardReward.
            let mut chosen = ArrayVec::new();
            let mut cards = ArrayVec::new();
            for _ in 0..3 {
                let rarity = self.roll_card_rarity(RoomType::Boss);
                let Some(card) = self.generate_reward_card(rarity, &chosen) else { return; };
                chosen.push(card.id);
                cards.push(card);
            }
            self.apply_encounter_reward_relic_hooks(&mut cards, RoomType::Boss);
            self.reward.items.push(RewardItem {
                kind: RewardItemKind::Card {
                    cards, closed: false,
                    reroll: Some(CardRewardRerollOptions::Encounter(RoomType::Boss)),
                    progress: Default::default(),
                },
                consumed: false, skippable: true, skip_completes: false,
                add_injury_after: false, neows_bones_final: false,
            });
        }
        // LastingCandy.BeforeCombatRewardOffered is once per rewards set, after
        // Populate and modifiers, and only when a CardReward is present.
        if self.reward.items.iter().any(|r| matches!(r.kind, RewardItemKind::Card { .. })) {
            for relic in self.run_ctx_mut().owned_relics_mut(crate::combat::PLAYER) {
                if relic.enabled && relic.id == RelicId::LastingCandy { relic.counter += 1; }
            }
        }
        // NRewardsScreen shows every reward as a button; the card list opens
        // only when its button is selected.
        self.reward.active = self.options.legacy_reward_modals.then_some(card_item);
        self.phase = RunPhase::CardReward;
        self.apply_prayer_wheel_rewards(room);
    }

    /// GoldReward in this RewardsSet; the legacy r7 lane claims it at once.
    pub(super) fn offer_gold_reward(&mut self, amount: i32) {
        if self.options.legacy_reward_modals {
            treasure::gain_gold(self.run_ctx_mut(), amount);
            return;
        }
        self.reward.items.push(RewardItem {
            kind: RewardItemKind::Gold(amount), consumed: false, skippable: true,
            skip_completes: true, add_injury_after: false, neows_bones_final: false,
        });
    }

    pub(super) fn append_combat_end_rewards(&mut self) {
        let owner = crate::combat::PLAYER; // Current persistent run's local owner.
        let pending = self.combat.as_mut().map(|c| std::mem::take(&mut c.end_rewards))
            .unwrap_or_default();
        for reward in pending {
            let target = match &reward {
                crate::combat::EndReward::Gold { owner, .. }
                | crate::combat::EndReward::Card { owner, .. }
                | crate::combat::EndReward::SpecialCard { owner, .. }
                | crate::combat::EndReward::CardRemoval { owner } => *owner,
            };
            if target != owner {
                // C# CombatRoom.ExtraRewards is per player. Another seat's
                // rewards must remain available for that seat, never player zero.
                self.combat.as_mut().unwrap().end_rewards.push(reward);
                continue;
            }
            let kind = match reward {
                crate::combat::EndReward::Card { owner: _, room } => {
                    // CardReward.Populate / CardFactory.CreateForReward: each
                    // of three cards draws rarity, candidate and upgrade in order.
                    let mut cards = ArrayVec::new();
                    let mut chosen = ArrayVec::new();
                    for _ in 0..3 {
                        let rarity = self.roll_card_rarity(room);
                        let Some(card) = self.generate_reward_card(rarity, &chosen) else { return; };
                        chosen.push(card.id);
                        cards.push(card);
                    }
                    self.apply_encounter_reward_relic_hooks(&mut cards, room);
                    RewardItemKind::Card { cards, closed: false,
                        reroll: Some(CardRewardRerollOptions::Encounter(room)),
                        progress: Default::default() }
                }
                crate::combat::EndReward::Gold { amount, .. } => {
                    // RunManager's current persistent run owner is PLAYER.
                    // Foreign-seat gold is retained above, with no draw here.
                    let gold = self.run_ctx_mut().rngs.rewards.next_int(amount as i64, amount as i64);
                    self.offer_gold_reward(gold as i32);
                    continue;
                }
                crate::combat::EndReward::SpecialCard { owner, card } =>
                    RewardItemKind::SpecialCard { owner, card },
                crate::combat::EndReward::CardRemoval { owner } =>
                    RewardItemKind::CardRemoval { owner },
            };
            self.reward.items.push(RewardItem {
                kind, consumed: false, skippable: true, skip_completes: true,
                add_injury_after: false, neows_bones_final: false,
            });
        }
    }
}
