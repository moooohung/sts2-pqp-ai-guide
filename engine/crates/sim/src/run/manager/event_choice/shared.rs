use super::*;
use crate::run::{event_vars, events};

impl RunManager {
    pub(in crate::run::manager) fn initialize_stone_of_all_time(&mut self) -> Result<(), &'static str> {
        // C# Player.Potions excludes empty slots, preserving inventory order.
        let slots: Vec<_> = self.run_ctx().potions.iter().enumerate()
            .filter_map(|(i, p)| p.is_some().then_some(i)).collect();
        let can_push = self.run_ctx().deck.iter()
            .any(|c| Self::event_can_enchant(c, "Vigorous"));
        let event = self.current_event.as_mut().ok_or("Stone event missing")?;
        event.ints[0] = if slots.is_empty() { -1 } else {
            slots[event.rng.choice_index(slots.len())] as i32
        };
        event.options.replace([
            EventOption::new("lift", "Lift", "Discard a potion, gain 10 Max HP"),
            EventOption::new("push", "Push", "Take 6 damage, enchant a card with Vigorous +8"),
        ]);
        event.options[0].enabled = event.ints[0] >= 0;
        event.options[1].enabled = can_push;
        Ok(())
    }

    pub(super) fn choose_stone_of_all_time(&mut self, mut event: EventState, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        self.unported = None;
        if option_id.is(EventOptionId::StoneOfAllTimeInitialLift) {
            let slot = usize::try_from(event.ints[0]).map_err(|_| "Stone potion missing")?;
            self.run_ctx_mut().potions[slot] = None;
            self.apply_event_effect(EventEffect::GainMaxHp(event_vars::stone_of_all_time::DRINK_MAX_HP_GAIN))?;
            event.rng.next_int_exclusive(0, 100);
            // The finished room still shows the event with Lift's NextInt(100) spent.
            self.replay_event = Some(event);
            self.phase = RunPhase::MapChoice;
        } else {
            self.apply_event_effect(EventEffect::LoseHp(event_vars::stone_of_all_time::PUSH_HP_LOSS))?;
            if self.phase == RunPhase::RunOver { return Ok(()); }
            let candidates: Vec<_> = self.run_ctx().deck.iter().enumerate()
                .filter_map(|(i, c)| Self::event_can_enchant(c, "Vigorous").then_some(i)).collect();
            if candidates.len() <= 1 {
                if let Some(&i) = candidates.first() {
                    if !crate::card::enchant::apply_static_enchantment(
                        &mut self.run_ctx_mut().deck[i], "Vigorous", event_vars::stone_of_all_time::PUSH_VIGOROUS_AMOUNT)
                    { return Err("Stone enchantment capacity exceeded"); }
                }
                event.rng.next_int_exclusive(0, 100);
                self.replay_event = Some(event);
                self.phase = RunPhase::MapChoice;
            } else {
                self.current_event = Some(event);
                self.begin_run_card_choice("event.stone_of_all_time.enchant",
                    "Choose a card to enchant with Vigorous", &candidates, 1, 1, false,
                    RunChoiceEffect::Enchant { name: EnchantmentId::Vigorous,
                        amount: event_vars::stone_of_all_time::PUSH_VIGOROUS_AMOUNT },
                    ChoiceResume::MapChoice);
            }
        }
        Ok(())
    }

    pub(super) fn choose_doll_room(&mut self, mut event: EventState, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        self.unported = None;
        if let Some(index) = option_id.offer_index(EventOptionId::DollRoomTakeTake) {
            let relic = *event.relics.get(index).ok_or("invalid doll choice")?;
            self.current_event = None;
            self.obtain_event_relic(relic)?;
            if self.unported.is_none() && self.phase == RunPhase::Event {
                self.phase = RunPhase::MapChoice;
            }
            return Ok(());
        }
        if option_id.is(EventOptionId::DollRoomInitialRandom) {
            let relic = events::doll_room::random(&mut event);
            self.current_event = None;
            self.obtain_event_relic(relic)?;
            if self.unported.is_none() && self.phase == RunPhase::Event {
                self.phase = RunPhase::MapChoice;
            }
            return Ok(());
        }
        let take_time = option_id.is(EventOptionId::DollRoomInitialTakeSomeTime);
        let damage = if take_time { event_vars::doll_room::TAKE_TIME_HP_LOSS } else { event_vars::doll_room::EXAMINE_HP_LOSS };
        self.apply_event_effect(EventEffect::LoseHp(damage))?;
        if self.run_ctx().hp == 0 || self.unported.is_some() {
            self.current_event = None;
            return Ok(());
        }
        let count = if take_time { 2 } else { 3 };
        events::doll_room::offer(&mut event, count);
        event.options.set_page(if take_time { crate::identity::EventPageId::DollRoomTakeSomeTime }
            else { crate::identity::EventPageId::DollRoomExamine }, events::native_identity::EventParameter::None);
        self.current_event = Some(event);
        self.phase = RunPhase::Event;
        Ok(())
    }

    pub(super) fn choose_self_help_book(&mut self, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        self.current_event = None;
        self.unported = None;
        if option_id.is(EventOptionId::SelfHelpBookInitialNoOptions) {
            self.phase = RunPhase::MapChoice;
            return Ok(());
        }
        // C# SelfHelpBook.SelectAndEnchant: exactly one, restricted by type.
        let (ty, enchantment, prompt) = match option_id.id {
            EventOptionId::SelfHelpBookInitialReadTheBack => (CardType::Attack, "Sharp", "Choose 1 cards to enchant with Sharp"),
            EventOptionId::SelfHelpBookInitialReadPassage => (CardType::Skill, "Nimble", "Choose a card to enchant with Nimble"),
            EventOptionId::SelfHelpBookInitialReadEntireBook => (CardType::Power, "Swift", "Choose a card to enchant with Swift"),
            _ => return Err("invalid book option"),
        };
        let candidates: Vec<_> = self.run_ctx().deck.iter().enumerate()
            .filter_map(|(i,c)| (c.card_type == ty && Self::event_can_enchant(c, enchantment)).then_some(i))
            .collect();
        // CardSelectCmd.FromDeckForEnchantment bypasses the UI when there
        // is only one eligible card and manual confirmation is not required.
        if candidates.len() <= 1 {
            if let Some(&index) = candidates.first() {
                if !crate::card::enchant::apply_static_enchantment(
                    &mut self.run_ctx_mut().deck[index], enchantment, event_vars::self_help_book::ENCHANTMENT_AMOUNT)
                { return Err("SelfHelpBook enchantment capacity exceeded"); }
            }
            self.phase = RunPhase::MapChoice;
            return Ok(());
        }
        self.begin_run_card_choice("event.self_help_book.enchant", prompt, &candidates, 1, 1, false,
            RunChoiceEffect::Enchant { name: EnchantmentId::from_name(enchantment).expect("book enchantment"),
                amount: event_vars::self_help_book::ENCHANTMENT_AMOUNT }, ChoiceResume::MapChoice);
        Ok(())
    }

    pub(super) fn choose_brain_leech(&mut self, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        self.current_event = None;
        self.unported = None;
        // C# BrainLeech.Rip: Damage then one colorless CardReward,
        // NoUpgradeRoll and NoCardPoolModifications.
        if option_id.is(EventOptionId::BrainLeechInitialRip) {
            self.apply_event_effect(EventEffect::LoseHp(event_vars::brain_leech::RIP_HP_LOSS))?;
            if self.run_ctx().hp == 0 { return Ok(()); }
            let item = self.make_noncombat_card_reward(event_vars::brain_leech::RIP_CARD_CHOICES,
                CardPool::Colorless, None, false, true, false)?;
            self.reward = RewardState::default();
            self.reward.items.push(item);
            self.reward.active = Some(0);
            self.phase = RunPhase::CardReward;
        } else {
            // C# ShareKnowledge: five distinct character cards with default
            // base odds, NoUpgradeRoll, noncancelable one-card grid.
            let mut cards = Vec::new();
            let mut chosen = Vec::new();
            for _ in 0..event_vars::brain_leech::FROM_CARD_CHOICE_COUNT {
                let rarity = self.roll_base_card_rarity();
                let card = self.generate_noncombat_card(self.character.into(), rarity, &chosen, false)?;
                chosen.push(card.id);
                cards.push(card);
            }
            for chunk in cards.chunks_mut(3) {
                let mut options: ArrayVec<Card, 4> = chunk.iter().cloned().collect();
                self.apply_card_reward_relic_hooks(&mut options, false);
                chunk.clone_from_slice(&options);
            }
            self.offer_card_grid("event:BRAIN_LEECH", cards, 1, 1, false, "Choose a card to add to your deck");
            self.pending_run_choice.as_mut().unwrap().single_select = true;
        }
        Ok(())
    }

    pub(super) fn choose_room_full_of_cheese(&mut self, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        self.current_event = None;
        if option_id.is(EventOptionId::RoomFullOfCheeseInitialGorge) {
            let mut cards = self.generate_uniform_cards(8, self.character.into(), CardRarity::Common, false, false)?;
            // Frozen r7 RoomFullOfCheese creates one CardReward whose
            // is_card_reward_creation flag remains true even though its
            // card_creation_source is OTHER. Apply late reward listeners
            // once to the complete 8-card grid so stateful listeners such
            // as Silver Crucible spend one use and affect every option.
            self.apply_card_reward_relic_hooks_slice(&mut cards, true);
            self.offer_card_grid("event:ROOM_FULL_OF_CHEESE", cards, 2, 2, false, "Choose 2 cards");
        } else {
            // RoomFullOfCheese.Search obtains the relic even after fatal Damage.
            self.apply_event_effect(EventEffect::LoseHp(event_vars::room_full_of_cheese::DAMAGE))?;
            self.obtain_event_relic(RelicId::ChosenCheese)?;
            self.phase = if self.run_ctx().hp <= 0 { RunPhase::RunOver } else { RunPhase::MapChoice };
        }
        Ok(())
    }

    pub(super) fn choose_this_or_that(&mut self, mut event: EventState) -> Result<(), &'static str> {
        // C# ThisOrThat.Ornate obtains RelicFactory's front-of-bag relic
        // (event Rng rarity roll), then adds Clumsy, in that order.
        let relic = self.pull_event_relic(&mut event.rng);
        self.obtain_event_relic(relic)?;
        if self.unported.is_some() {
            self.current_event = Some(event);
            return Ok(());
        }
        self.add_card_to_deck(CardId::Clumsy)?;
        self.current_event = None;
        self.unported = None;
        self.phase = RunPhase::MapChoice;
        Ok(())
    }

    pub(super) fn choose_potion_courier(&mut self, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        let mut potions = Vec::new();
        if option_id.is(EventOptionId::PotionCourierInitialGrabPotions) {
            let foul = PotionId::Foulpotion;
            potions.extend([foul; event_vars::potion_courier::FOUL_POTIONS]);
        } else if let Some(potion) = self.roll_event_potion_rarity(PotionRarity::Uncommon) {
            potions.push(potion);
        }
        self.current_event = None;
        self.unported = None;
        self.reward = RewardState::default();
        for potion in potions {
            self.reward.items.push(RewardItem {
                kind: RewardItemKind::Potion(potion),
                consumed: false,
                skippable: true,
                skip_completes: true,
                add_injury_after: false,
                neows_bones_final: false,
            });
        }
        if self.reward.items.is_empty() {
            self.phase = RunPhase::MapChoice;
        } else {
            self.reward.active = if self.reward.items.len() == 1 { Some(0) } else { None };
            self.phase = RunPhase::CardReward;
        }
        Ok(())
    }

    pub(super) fn choose_symbiote(&mut self, event: EventState, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        let (candidates, prompt, effect): (Vec<usize>, &'static str, RunChoiceEffect) =
            if option_id.is(EventOptionId::SymbioteInitialApproach) {
            (
                self.run_ctx()
                    .deck
                    .iter()
                    .enumerate()
                    .filter_map(|(index, card)| {
                        Self::event_can_enchant(card, "Corrupted").then_some(index)
                    })
                    .collect(),
                "Choose a card to enchant with Corrupted",
                RunChoiceEffect::Enchant {
                    name: EnchantmentId::Corrupted,
                    amount: 1,
                },
            )
        } else {
            (
                self.transformable_deck_indices(),
                "Choose a card to transform",
                RunChoiceEffect::TransformEventRng,
            )
        };
        self.unported = None;
        if candidates.is_empty() {
            self.current_event = None;
            self.phase = RunPhase::MapChoice;
            return Ok(());
        }
        // Approach enchants one card; Kill With Fire transforms CardsVar cards.
        let count = if option_id.is(EventOptionId::SymbioteInitialKillWithFire) { event_vars::symbiote::CARDS } else { 1 };
        self.current_event = option_id.is(EventOptionId::SymbioteInitialKillWithFire).then_some(event);
        self.begin_run_card_choice(
            "event.symbiote.select",
            prompt,
            &candidates,
            count,
            count,
            false,
            effect,
            ChoiceResume::MapChoice,
        );
        Ok(())
    }

    pub(super) fn choose_the_legends_were_true(&mut self, mut event: EventState, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        let resolution =
            events::choose(&mut event, option_id).ok_or("event option unported")?;
        for effect in resolution.effects {
            self.apply_event_effect(effect)?;
        }
        self.current_event = None;
        self.unported = None;
        if self.run_ctx().hp <= 0 {
            self.phase = RunPhase::RunOver;
            return Ok(());
        }
        self.reward = RewardState::default();
        if let Some(potion) = self.roll_event_potion() {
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
}
