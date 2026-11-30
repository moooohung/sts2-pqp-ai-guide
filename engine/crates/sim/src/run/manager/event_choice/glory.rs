use super::*;
use crate::run::{event_vars, events};

impl RunManager {
    /// WarHistorianRepy.cs (solo): the initial choice completes the first
    /// Lantern Key; a remaining key offers the other unlock, which removes all.
    pub(super) fn choose_war_historian_repy(&mut self, mut event: EventState, option_id: EventOptionIdentity)
        -> Result<(), &'static str> {
        self.unported = None;
        let second = event.ints[0] != 0;
        let mut removed = 0;
        self.run_ctx_mut().retain_run_deck_cards(|card| {
            let keep = card.id != CardId::LanternKey || (!second && removed == 1);
            if !keep { removed += 1; }
            keep
        });
        let cage = option_id.is(EventOptionId::WarHistorianRepyInitialUnlockCage);
        let another = !second && self.run_ctx().deck.iter().any(|card| card.id == CardId::LanternKey);
        if another {
            event.ints[0] = 1;
            event.options.clear();
            let (page, option) = if cage {
                (crate::identity::EventPageId::WarHistorianRepyUnlockCage,
                    EventOption::new("unlock_chest", "Unlock Chest", "Gain 2 relics and 2 potions"))
            } else {
                (crate::identity::EventPageId::WarHistorianRepyUnlockChest,
                    EventOption::new("unlock_cage", "Unlock Cage", "Gain History Course"))
            };
            event.options.set_page(page, events::native_identity::EventParameter::None);
            event.options.push(option);
            self.current_event = Some(event);
        }
        if cage {
            self.obtain_event_relic(RelicId::HistoryCourse)?;
            self.phase = if another { RunPhase::Event } else { RunPhase::MapChoice };
            return Ok(());
        }
        // UnlockChest: OfferCustom [PotionReward, PotionReward, RelicReward, RelicReward].
        self.reward = RewardState::default();
        for _ in 0..2 {
            let Some(id) = self.roll_potion() else { return Err("Repy potion reward missing"); };
            self.reward.items.push(RewardItem {
                kind: RewardItemKind::Potion(id), consumed: false, skippable: true,
                skip_completes: true, add_injury_after: false, neows_bones_final: false,
            });
        }
        for _ in 0..2 {
            let relic = self.pull_player_relic(None, false);
            self.reward.items.push(RewardItem {
                kind: RewardItemKind::Relic(relic), consumed: false, skippable: true,
                skip_completes: true, add_injury_after: false, neows_bones_final: false,
            });
        }
        self.reward.active = None;
        self.reward.stay_in_container = true;
        self.phase = RunPhase::CardReward;
        Ok(())
    }

    pub(super) fn choose_round_tea_party(&mut self, mut event: EventState, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        // RoundTeaParty.PickFight only changes page; effects are awaited
        // by ContinueFight. EnjoyTea obtains before healing.
        if option_id.is(EventOptionId::RoundTeaPartyInitialPickFight) && event.ints[0]==0 {
            event.ints[0]=1;event.options.clear();
            event.options.set_page(crate::identity::EventPageId::RoundTeaPartyPickFight,
                events::native_identity::EventParameter::None);
            event.options.push(EventOption::new("continue_fight","Continue Fight","Take 11 damage, gain a relic"));
            self.current_event=Some(event);
            return Ok(());
        }
        self.current_event=None;self.phase=RunPhase::MapChoice;
        if option_id.is(EventOptionId::RoundTeaPartyInitialEnjoyTea) && event.ints[0]==0 {
            self.obtain_event_relic(RelicId::RoyalPoison)?;
            self.apply_event_effect(EventEffect::Heal(self.run_ctx().max_hp))?;
        } else if option_id.is(EventOptionId::RoundTeaPartyPickFightContinueFight) && event.ints[0]==1 {
            self.apply_event_effect(EventEffect::LoseHp(event_vars::round_tea_party::DAMAGE))?;
            let id=self.pull_event_relic(&mut event.rng);
            self.obtain_event_relic(id)?;
        } else {return Err("invalid Round Tea Party input");}
        Ok(())
    }

    pub(super) fn choose_grave_of_the_forgotten(&mut self) -> Result<(), &'static str> {
        self.add_card_to_deck(CardId::Decay)?;
        let candidates: Vec<usize> = self
            .run_ctx()
            .deck
            .iter()
            .enumerate()
            .filter_map(|(index, card)| Self::event_can_enchant(card, "SoulsPower").then_some(index))
            .collect();
        self.current_event = None;
        self.unported = None;
        if candidates.is_empty() {
            self.phase = RunPhase::MapChoice;
            return Ok(());
        }
        self.begin_run_card_choice(
            "event.grave_of_the_forgotten.enchant",
            "Choose a card to enchant with Soul's Power",
            &candidates,
            1,
            1,
            false,
            RunChoiceEffect::Enchant {
                name: EnchantmentId::SoulsPower,
                amount: 1,
            },
            ChoiceResume::MapChoice,
        );
        Ok(())
    }
}
