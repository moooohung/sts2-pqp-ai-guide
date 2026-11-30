use super::*;
use crate::run::{event_vars, events};

impl RunManager {
    pub(super) fn choose_whispering_hollow(&mut self, mut event: EventState, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        self.unported = None;
        if option_id.is(EventOptionId::WhisperingHollowInitialGold) {
            // WhisperingHollow.Gold / PotionReward.Populate: two separate
            // factory calls (duplicates allowed), owner's Rewards stream.
            self.current_event = None;
            self.apply_event_effect(EventEffect::LoseGold(event.ints[0]))?;
            self.reward = RewardState::default();
            for _ in 0..2 {
                let Some(id) = self.roll_potion() else { return Ok(()); };
                self.reward.items.push(RewardItem {
                    kind: RewardItemKind::Potion(id), consumed: false, skippable: true,
                    skip_completes: true, add_injury_after: false, neows_bones_final: false,
                });
            }
            self.reward.active = None; // OfferCustom shows the rewards container.
            self.reward.stay_in_container = true;
            self.phase = RunPhase::CardReward;
        } else {
            // WhisperingHollow.Hug transforms with base.Rng before Damage.
            let candidates = self.transformable_deck_indices();
            if candidates.len() <= 1 {
                for index in candidates {
                    let id = self.run_ctx().deck[index].instance_id;
                    self.transform_deck_card_with_rng(id, &mut event.rng)?;
                }
                self.apply_event_effect(EventEffect::LoseHp(event_vars::whispering_hollow::HP_LOSS))?;
                self.phase = if self.run_ctx().hp == 0 { RunPhase::RunOver } else { RunPhase::MapChoice };
            } else {
                self.current_event = Some(event);
                self.begin_run_card_choice("event.whispering_hollow.hug", "Choose a card to transform", &candidates, 1, 1, false,
                    RunChoiceEffect::TransformEventRngAndDamage(event_vars::whispering_hollow::HP_LOSS), ChoiceResume::MapChoice);
            }
        }
        Ok(())
    }

    pub(super) fn choose_jungle_maze_adventure(&mut self, mut event: EventState, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        self.unported = None;
        let solo = option_id.is(EventOptionId::JungleMazeAdventureInitialSoloQuest);
        if solo {
            // StableShuffle consumes one parent draw in 0.113, even for these cosmetic VFX.
            event.rng.shuffle(&mut [0, 1, 2]);
            self.apply_event_effect(EventEffect::LoseHp(event_vars::jungle_maze_adventure::SOLO_HP))?;
        }
        // JungleMazeAdventure.cs:87-88 grants the gold even after fatal damage.
        if self.unported.is_none() {
            self.apply_event_effect(EventEffect::GainGold(event.ints[if solo { 0 } else { 1 }]))?;
        }
        self.replay_event = Some(event);
        self.current_event = None;
        self.phase = if self.run_ctx().hp == 0 { RunPhase::RunOver } else { RunPhase::MapChoice };
        Ok(())
    }

    pub(super) fn choose_sapphire_seed(&mut self, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        // C# SapphireSeed.Eat/Plant: heal before the upgrade selector;
        // Sown uses the ordinary CanEnchant predicate and no random choice.
        self.current_event = None;
        self.unported = None;
        self.phase = RunPhase::MapChoice;
        let (candidates, prompt, effect) = if option_id.is(EventOptionId::SapphireSeedInitialEat) {
            self.apply_event_effect(EventEffect::Heal(event_vars::sapphire_seed::HEAL))?;
            (self.upgradable_deck_indices(), "Choose 1 cards to upgrade", RunChoiceEffect::Upgrade)
        } else {
            let candidates = self.run_ctx().deck.iter().enumerate()
                .filter_map(|(i,c)| Self::event_can_enchant(c, "Sown").then_some(i)).collect();
            (candidates, "Choose a card to enchant with Sown",
                RunChoiceEffect::Enchant { name: EnchantmentId::Sown, amount: 1 })
        };
        if !candidates.is_empty() {
            self.begin_run_card_choice("event.sapphire_seed.select", prompt, &candidates, 1, 1, false,
                effect, ChoiceResume::MapChoice);
            if candidates.len() == 1 { self.resolve_run_choice(0)?; }
        }
        Ok(())
    }

    pub(super) fn choose_tablet_of_truth(&mut self, mut event: EventState, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        // C# TabletOfTruth.Decipher / GetDecipherCost / LoseMaxHpAndUpgrade.
        if option_id.is(EventOptionId::TabletOfTruthInitialSmash)
            || option_id.is(EventOptionId::TabletOfTruthDecipherGiveUp) {
            if option_id.is(EventOptionId::TabletOfTruthInitialSmash) {
                self.apply_event_effect(EventEffect::Heal(event_vars::tablet_of_truth::SMASH_HP_GAIN))?;
            }
            self.phase = RunPhase::MapChoice;
            return Ok(());
        }
        let cost = event.ints[1];
        if cost >= self.run_ctx().max_hp {
            // LoseMaxHpAndUpgrade: max HP to one, then an unforced Kill
            // that Fairy or Lizard Tail can prevent; no upgrade either way.
            self.apply_event_effect(EventEffect::LoseMaxHp(self.run_ctx().max_hp - 1))?;
            slippery_bridge::kill_event_player(self.run_ctx_mut());
            if self.run_ctx().hp == 0 {
                self.phase = RunPhase::RunOver; // Simulator terminal-death convention.
                return Ok(());
            }
        } else {
            self.apply_event_effect(EventEffect::LoseMaxHp(cost))?;
            let candidates = self.upgradable_deck_indices();
            if event.ints[0] == 4 {
                for index in candidates { self.run_ctx_mut().upgrade_deck_card(index); }
            } else if !candidates.is_empty() {
                let index = candidates[event.rng.choice_index(candidates.len())];
                self.run_ctx_mut().upgrade_deck_card(index);
            }
        }
        event.ints[0] += 1;
        if event.ints[0] == 5 {
            self.phase = RunPhase::MapChoice;
        } else {
            event.ints[1] = match event.ints[0] {
                1 => 6, 2 => 12, 3 => 24, 4 => self.run_ctx().max_hp - 1,
                _ => unreachable!(),
            };
            event.options.clear();
            event.options.set_page(crate::identity::EventPageId::TabletOfTruthDecipherDecipherCount,
                events::native_identity::EventParameter::Counter(event.ints[0]));
            event.options.push(events::EventOption::new("decipher", "Decipher", "")
                .with_dynamic_description(EventDescription::TabletDecipherCost(event.ints[1])));
            event.options.push(events::EventOption::new("give_up", "Give Up", "Stop deciphering"));
            self.current_event = Some(event);
            self.phase = RunPhase::Event;
        }
        Ok(())
    }

    pub(super) fn choose_luminous_choir(&mut self, mut event: EventState, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        self.current_event = None;
        self.unported = None;
        self.phase = RunPhase::MapChoice;
        // C# LuminousChoir.ReachIntoTheFlesh removes before adding the curse;
        // OfferTribute spends the event's retained price before pulling a relic.
        if option_id.is(EventOptionId::LuminousChoirInitialReachIntoTheFlesh) {
            let curse = CardId::from_name("SPORE_MIND").ok_or("SporeMind missing")?;
            let candidates = self.removable_deck_indices();
            let count = candidates.len().min(2);
            if count == 0 {
                self.add_card_to_deck(curse)?;
            } else if candidates.len() <= 2 {
                // C# CardSelectCmd.FromDeckGeneric returns the entire list
                // without opening UI when available count <= MinSelect.
                let selected: Vec<_> = candidates.iter().map(|&i| self.run_ctx().deck[i].instance_id).collect();
                self.run_ctx_mut().retain_run_deck_cards(|c| !selected.contains(&c.instance_id));
                self.add_card_to_deck(curse)?;
            } else {
                self.begin_run_card_choice("event.luminous_choir.remove", "Choose 2 cards to remove", &candidates,
                    count, count, false, RunChoiceEffect::RemoveAndAddCard(curse), ChoiceResume::MapChoice);
                // CardSelectorPrefs(prompt, 2) has no manual-confirm flag.
            }
        } else {
            self.apply_event_effect(EventEffect::LoseGold(event.ints[0]))?;
            let relic = self.pull_event_relic(&mut event.rng);
            self.obtain_event_relic(relic)?;
        }
        Ok(())
    }

    pub(super) fn choose_aroma_of_chaos(&mut self, event: EventState, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        let let_go = option_id.is(EventOptionId::AromaOfChaosInitialLetGo);
        let (candidates, prompt, effect) = if let_go {
            (
                self.transformable_deck_indices(),
                "Choose a card to transform",
                RunChoiceEffect::TransformEventRng,
            )
        } else {
            (
                self.upgradable_deck_indices(),
                "Choose a card to upgrade",
                RunChoiceEffect::Upgrade,
            )
        };
        self.unported = None;
        if candidates.is_empty() {
            self.current_event = None;
            self.phase = RunPhase::MapChoice;
            return Ok(());
        }
        self.current_event = let_go.then_some(event);
        self.begin_run_card_choice(
            "event.aroma_of_chaos.select",
            prompt,
            &candidates,
            1,
            1,
            false,
            effect,
            ChoiceResume::MapChoice,
        );
        Ok(())
    }

    pub(super) fn choose_morphic_grove(&mut self, event: EventState) -> Result<(), &'static str> {
        self.run_ctx_mut().gold = 0;
        let candidates = self.transformable_deck_indices();
        let count = candidates.len().min(2);
        self.unported = None;
        if count == 0 {
            self.current_event = None;
            self.phase = RunPhase::MapChoice;
            return Ok(());
        }
        self.current_event = Some(event);
        self.begin_run_card_choice(
            "event.morphic_grove.transform",
            "Choose 2 cards to transform",
            &candidates,
            count,
            count,
            false,
            RunChoiceEffect::TransformEventRng,
            ChoiceResume::MapChoice,
        );
        Ok(())
    }

    pub(super) fn choose_wood_carvings(&mut self, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        let (candidates, prompt, effect): (Vec<usize>, &'static str, RunChoiceEffect) =
            if option_id.is(EventOptionId::WoodCarvingsInitialSnake) {
            (
                self.run_ctx()
                    .deck
                    .iter()
                    .enumerate()
                    .filter_map(|(index, card)| {
                        Self::event_can_enchant(card, "Slither").then_some(index)
                    })
                    .collect(),
                "Choose a card to enchant with Slither",
                RunChoiceEffect::Enchant {
                    name: EnchantmentId::Slither,
                    amount: 1,
                },
            )
        } else {
            let bird = option_id.is(EventOptionId::WoodCarvingsInitialBird);
            let target = if bird {
                CardId::Peck
            } else {
                CardId::ToricToughness
            };
            (
                self.run_ctx()
                    .deck
                    .iter()
                    .enumerate()
                    .filter_map(|(index, card)| {
                        (card.rarity == CardRarity::Basic
                            && card.id != CardId::AscendersBane
                            && card.card_type != CardType::Quest
                            && !card.has_kw(KW_ETERNAL))
                        .then_some(index)
                    })
                    .collect(),
                if bird {
                    "Choose a Basic card to transform into Peck"
                } else {
                    "Choose a Basic card to transform into Toric Toughness"
                },
                RunChoiceEffect::RemoveAndAddCard(target),
            )
        };
        self.current_event = None;
        self.unported = None;
        if candidates.is_empty() {
            self.phase = RunPhase::MapChoice;
            return Ok(());
        }
        self.begin_run_card_choice(
            "event.wood_carvings.enchant",
            prompt,
            &candidates,
            1,
            1,
            false,
            effect,
            ChoiceResume::MapChoice,
        );
        Ok(())
    }

    pub(super) fn fight_dense_vegetation(&mut self) -> Result<(), &'static str> {
        // C# DenseVegetation.Fight passes empty EXTRA rewards; the ordinary
        // Monster room still generates its gold/potion/card rewards.
        self.current_event = None;
        self.unported = None;
        self.enter_encounter(RoomType::Monster, EncounterId::DenseVegetationEvent)
    }

    pub(super) fn bathe_at_wellspring(&mut self) -> Result<(), &'static str> {
        // RemoveAndAddCard adds exactly one card: Wellspring's BatheCurses.
        const _: () = assert!(event_vars::wellspring::BATHE_CURSES == 1);
        let candidates = self.removable_deck_indices();
        let guilty = CardId::from_name("GUILTY").ok_or("Guilty card missing")?;
        self.current_event = None;
        self.unported = None;
        if candidates.is_empty() {
            self.add_card_to_deck(guilty)?;
            self.phase = RunPhase::MapChoice;
            return Ok(());
        }
        self.begin_run_card_choice(
            "event.wellspring.remove",
            "Choose 1 card to remove",
            &candidates,
            1,
            1,
            false,
            RunChoiceEffect::RemoveAndAddCard(guilty),
            ChoiceResume::MapChoice,
        );
        Ok(())
    }

    pub(super) fn bottle_wellspring(&mut self) -> Result<(), &'static str> {
        let potion = self.roll_event_potion();
        self.current_event = None;
        self.unported = None;
        self.reward = RewardState::default();
        if let Some(potion) = potion {
            self.reward.items.push(RewardItem {
                kind: RewardItemKind::Potion(potion),
                consumed: false,
                skippable: true,
                skip_completes: true,
                add_injury_after: false,
                neows_bones_final: false,
            });
            self.reward.active = Some(0);
            self.phase = RunPhase::CardReward;
        } else {
            self.phase = RunPhase::MapChoice;
        }
        Ok(())
    }

    pub(super) fn choose_unrest_site(&mut self, mut event: EventState, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        let resolution =
            events::choose(&mut event, option_id).ok_or("event option unported")?;
        for effect in resolution.effects {
            self.apply_event_effect(effect)?;
        }
        // C# UnrestSite.Kill obtains directly; there is no skippable reward modal.
        let relic = self.pull_event_relic(&mut event.rng);
        self.obtain_event_relic(relic)?;
        self.current_event = None;
        if self.unported.is_none() {
            self.phase = RunPhase::MapChoice;
        }
        Ok(())
    }
}
