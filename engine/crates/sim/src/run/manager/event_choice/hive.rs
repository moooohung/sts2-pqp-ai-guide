use super::*;
use crate::run::{event_vars, events};

impl RunManager {
    pub(in crate::run::manager) fn initialize_colorful_philosophers(&mut self) -> Result<(), &'static str> {
        let mut event = self.current_event.take().ok_or("Colorful Philosophers event missing")?;
        // UnlockState.all.CharacterCardPools holds every character pool, the
        // Fool's included; only the owner's own pool is skipped.
        let mut available: Vec<usize> = (0..PHILOSOPHER_POOL_ORDER.len())
            .filter(|&pool| PHILOSOPHER_POOL_ORDER[pool] != self.character).collect();
        while available.len() > 3 {
            let index = event.rng.choice_index(available.len());
            available.remove(index);
        }
        event.options.clear();
        event.ints[0] = available.len() as i32;
        for (index, position) in available.into_iter().enumerate() {
            let pool = PHILOSOPHER_POOL_ORDER[position];
            event.ints[index + 1] = position as i32;
            let (id, label, description) = match index {
                0 => ("pool_1", philosopher_label(pool), philosopher_description(pool)),
                1 => ("pool_2", philosopher_label(pool), philosopher_description(pool)),
                2 => ("pool_3", philosopher_label(pool), philosopher_description(pool)),
                _ => unreachable!(),
            };
            event.options.push(EventOption::new(id, label, description));
        }
        self.current_event = Some(event);
        Ok(())
    }

    pub(super) fn choose_field_of_man_sized_holes(&mut self, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        self.unported = None;
        self.current_event = None;
        if option_id.is(EventOptionId::FieldOfManSizedHolesInitialResist) {
            let curse = CardId::Normality;
            let candidates = self.removable_deck_indices();
            let cards = event_vars::field_of_man_sized_holes::CARDS;
            let count = candidates.len().min(cards);
            if candidates.len() <= cards {
                let selected: Vec<u32> = candidates.iter()
                    .map(|&index| self.run_ctx().deck[index].instance_id).collect();
                self.run_ctx_mut().retain_run_deck_cards(|card| !selected.contains(&card.instance_id));
                self.add_card_to_deck(curse)?;
                self.phase = RunPhase::MapChoice;
            } else {
                self.begin_run_card_choice(
                    "event.field_of_man_sized_holes.remove",
                    "Choose 2 cards to remove",
                    &candidates,
                    count,
                    count,
                    false,
                    RunChoiceEffect::RemoveAndAddCard(curse),
                    ChoiceResume::MapChoice,
                );
            }
        } else {
            let candidates: Vec<usize> = self.run_ctx().deck.iter().enumerate()
                .filter_map(|(index, card)| Self::event_can_enchant(card, "PerfectFit").then_some(index))
                .collect();
            if candidates.len() <= 1 {
                if let Some(&index) = candidates.first()
                    && !crate::card::enchant::apply_static_enchantment(
                        &mut self.run_ctx_mut().deck[index], "PerfectFit", 1)
                {
                    return Err("Perfect Fit enchantment capacity exceeded");
                }
                self.phase = RunPhase::MapChoice;
            } else {
                self.begin_run_card_choice(
                    "event.field_of_man_sized_holes.enchant",
                    "Choose a card to enchant with Perfect Fit",
                    &candidates,
                    1,
                    1,
                    false,
                    RunChoiceEffect::Enchant { name: EnchantmentId::PerfectFit, amount: 1 },
                    ChoiceResume::MapChoice,
                );
            }
        }
        Ok(())
    }

    pub(super) fn choose_infested_automaton(&mut self, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        self.current_event = None;
        self.unported = None;
        let card = if option_id.is(EventOptionId::InfestedAutomatonInitialStudy) {
            self.generate_filtered_noncombat_card(Some(CardType::Power), None, None)?
        } else {
            self.generate_filtered_noncombat_card(None, Some(0), Some(false))?
        };
        self.add_card_instance_to_deck(card)?;
        if self.unported.is_none() {
            self.phase = RunPhase::MapChoice;
        }
        Ok(())
    }

    pub(super) fn choose_spirit_grafter(&mut self, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        self.current_event = None;
        self.unported = None;
        if option_id.is(EventOptionId::SpiritGrafterInitialLetItIn) {
            for effect in events::spirit_grafter::accept() {
                self.apply_event_effect(effect)?;
            }
            if self.unported.is_none() {
                self.phase = RunPhase::MapChoice;
            }
            return Ok(());
        }
        let candidates = self.upgradable_deck_indices();
        if candidates.len() <= 1 {
            if let Some(&index) = candidates.first() {
                self.run_ctx_mut().upgrade_deck_card(index);
            }
            self.apply_event_effect(EventEffect::LoseHp(events::spirit_grafter::REJECTION_DAMAGE))?;
            if self.run_ctx().hp > 0 && self.unported.is_none() {
                self.phase = RunPhase::MapChoice;
            }
        } else {
            self.begin_run_card_choice(
                "event.spirit_grafter.upgrade",
                "Choose a card to upgrade",
                &candidates,
                1,
                1,
                false,
                RunChoiceEffect::UpgradeAndDamage(events::spirit_grafter::REJECTION_DAMAGE),
                ChoiceResume::MapChoice,
            );
        }
        Ok(())
    }

    pub(super) fn choose_colorful_philosophers(&mut self, event: EventState, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        let index = option_id.offer_index(EventOptionId::ColorfulPhilosophersInitialCardPoolEnergyColorNameToUpperInvariant)
            .ok_or("invalid philosopher pool")?;
        let pool_index = *event.ints.get(index + 1).ok_or("invalid philosopher pool")? as usize;
        let pool = *PHILOSOPHER_POOL_ORDER.get(pool_index).ok_or("invalid philosopher pool")?;
        self.current_event = None;
        self.unported = None;
        self.reward = RewardState::default();
        self.reward.stay_in_container = true;
        for rarity in [CardRarity::Common, CardRarity::Uncommon, CardRarity::Rare] {
            let item = self.make_noncombat_card_reward_with_pool_modifications(
                event_vars::colorful_philosophers::CARDS, pool.into(), Some(rarity), true, false, false, false)?;
            self.reward.items.push(item);
        }
        self.reward.active = None;
        self.phase = RunPhase::CardReward;
        Ok(())
    }

    pub(super) fn choose_the_lantern_key(&mut self, mut event: EventState, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        self.unported = None;
        match events::lantern_key::choose(&mut event, option_id)? {
            events::lantern_key::Action::Return(effect) => {
                self.current_event = None;
                self.apply_event_effect(effect)?;
                self.phase = RunPhase::MapChoice;
            }
            events::lantern_key::Action::Keep => {
                event.options.set_page(crate::identity::EventPageId::TheLanternKeyKeepTheKey,
                    events::native_identity::EventParameter::None);
                self.current_event = Some(event);
                self.phase = RunPhase::Event;
            }
            events::lantern_key::Action::Fight => {
                let iid = self.run_ctx_mut().new_card_id();
                self.lantern_key_reward = Some(
                    Card::from_factory(events::lantern_key::CARD, false, iid)
                        .ok_or("Lantern Key card factory missing")?);
                self.current_event = None;
                self.start_prepared_event_combat(events::lantern_key::ENCOUNTER)?;
            }
        }
        Ok(())
    }

    pub(super) fn choose_amalgamator(&mut self, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        let (tag, target, prompt) = if option_id.is(EventOptionId::AmalgamatorInitialCombineStrikes) {
            (
                CardTag::Strike,
                CardId::UltimateStrike,
                "Choose 2 Strikes to combine",
            )
        } else {
            (
                CardTag::Defend,
                CardId::UltimateDefend,
                "Choose 2 Defends to combine",
            )
        };
        let candidates: Vec<usize> = self
            .run_ctx()
            .deck
            .iter()
            .enumerate()
            .filter_map(|(index, card)| {
                (card.rarity == CardRarity::Basic
                    && card.id != CardId::AscendersBane
                    && card.card_type != CardType::Quest
                    && !card.has_kw(KW_ETERNAL)
                    && card.has_tag(tag))
                .then_some(index)
            })
            .collect();
        self.current_event = None;
        self.unported = None;
        if candidates.len() < 2 {
            self.phase = RunPhase::MapChoice;
            return Ok(());
        }
        self.begin_run_card_choice(
            "event.amalgamator.select",
            prompt,
            &candidates,
            2,
            2,
            false,
            RunChoiceEffect::RemoveAndAddCard(target),
            ChoiceResume::MapChoice,
        );
        Ok(())
    }

    pub(super) fn choose_zen_weaver(&mut self, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        let candidates = self.removable_deck_indices();
        let (wanted, gold, prompt) = if option_id.is(EventOptionId::ZenWeaverInitialEmotionalAwareness) {
            (1, event_vars::zen_weaver::EMOTIONAL_AWARENESS_COST, "Choose 1 card to remove")
        } else {
            (2, event_vars::zen_weaver::ARACHNID_ACUPUNCTURE_COST, "Choose 2 cards to remove")
        };
        let count = wanted.min(candidates.len());
        self.current_event = None;
        self.unported = None;
        if count == 0 {
            self.run_ctx_mut().gold = (self.run_ctx().gold - gold).max(0);
            self.phase = RunPhase::MapChoice;
            return Ok(());
        }
        self.begin_run_card_choice(
            "event.zen_weaver.remove",
            prompt,
            &candidates,
            count,
            count,
            false,
            RunChoiceEffect::RemoveAndLoseGold(gold),
            ChoiceResume::MapChoice,
        );
        Ok(())
    }
}
