use super::*;
use crate::run::event_vars;

impl RunManager {
    pub(super) fn choose_doors_light(&mut self) -> Result<(), &'static str> {
        // DoorsOfLightAndDark.cs:23: FromDeckForUpgrade(1); no event RNG.
        let candidates = self.upgradable_deck_indices();
        self.current_event = None;
        self.unported = None;
        if candidates.is_empty() {
            self.phase = RunPhase::MapChoice;
            return Ok(());
        }
        self.begin_run_card_choice("event.doors_of_light_and_dark.upgrade", "Choose a card to upgrade",
            &candidates, 1, 1, false, RunChoiceEffect::Upgrade, ChoiceResume::MapChoice);
        Ok(())
    }

    pub(super) fn choose_doors_dark(&mut self) -> Result<(), &'static str> {
        let candidates = self.removable_deck_indices();
        self.current_event = None;
        self.unported = None;
        if candidates.is_empty() {
            self.phase = RunPhase::MapChoice;
            return Ok(());
        }
        self.begin_run_card_choice(
            "event.doors_of_light_and_dark.remove",
            "Choose 1 card to remove",
            &candidates,
            1,
            1,
            false,
            RunChoiceEffect::Remove { damage_after: 0 },
            ChoiceResume::MapChoice,
        );
        Ok(())
    }

    pub(super) fn bottle_drowning_beacon(&mut self) -> Result<(), &'static str> {
        let potion = PotionId::Glowwaterpotion;
        self.current_event = None;
        self.unported = None;
        self.reward = RewardState::default();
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
        Ok(())
    }

    pub(super) fn choose_spiraling_whirlpool(&mut self) -> Result<(), &'static str> {
        let candidates: Vec<usize> = self
            .run_ctx()
            .deck
            .iter()
            .enumerate()
            .filter_map(|(index, card)| Self::event_can_enchant(card, "Spiral").then_some(index))
            .collect();
        self.current_event = None;
        self.unported = None;
        if candidates.is_empty() {
            self.phase = RunPhase::MapChoice;
            return Ok(());
        }
        self.begin_run_card_choice(
            "event.spiraling_whirlpool.enchant",
            "Choose a card to enchant with Spiral",
            &candidates,
            1,
            1,
            false,
            RunChoiceEffect::Enchant {
                name: EnchantmentId::Spiral,
                amount: 1,
            },
            ChoiceResume::MapChoice,
        );
        Ok(())
    }

    pub(super) fn choose_waterlogged_scriptorium(&mut self, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        let quill = option_id.is(EventOptionId::WaterloggedScriptoriumInitialTentacleQuill);
        use event_vars::waterlogged_scriptorium as w;
        let cost = if quill { w::GOLD } else { w::PRICKLY_SPONGE_GOLD };
        let required = if quill { 1 } else { w::CARDS };
        self.run_ctx_mut().gold -= cost;
        let candidates: Vec<usize> = self
            .run_ctx()
            .deck
            .iter()
            .enumerate()
            .filter_map(|(index, card)| {
                Self::event_can_enchant(card, "Steady").then_some(index)
            })
            .collect();
        let count = required.min(candidates.len());
        self.current_event = None;
        self.unported = None;
        if count == 0 {
            self.phase = RunPhase::MapChoice;
            return Ok(());
        }
        self.begin_run_card_choice(
            "event:WATERLOGGED_SCRIPTORIUM",
            if count == 1 {
                "Choose a card to enchant with Steady"
            } else {
                "Choose 2 cards to enchant with Steady"
            },
            &candidates,
            count,
            count,
            false,
            RunChoiceEffect::Enchant {
                name: EnchantmentId::Steady,
                amount: 1,
            },
            ChoiceResume::MapChoice,
        );
        Ok(())
    }
}
