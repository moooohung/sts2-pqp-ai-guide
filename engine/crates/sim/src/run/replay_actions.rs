use super::{RunAction, RunActionKind, RunManager, RunPhase};

fn hand_choice_sub_kind(
    src: crate::choice::ChoiceSrc,
    allow_skip: bool,
    is_multi: bool,
    min: u16,
    selected_empty: bool,
) -> i32 {
    match src {
        crate::choice::ChoiceSrc::Card(crate::tables::CardId::Armaments) => 6,
        crate::choice::ChoiceSrc::Card(crate::tables::CardId::Purity)
        | crate::choice::ChoiceSrc::Card(crate::tables::CardId::Guards) => 4,
        crate::choice::ChoiceSrc::Card(crate::tables::CardId::Survivor)
        | crate::choice::ChoiceSrc::Card(crate::tables::CardId::TrueGrit)
        | crate::choice::ChoiceSrc::Card(crate::tables::CardId::BurningPact)
        | crate::choice::ChoiceSrc::Card(crate::tables::CardId::Brand)
        | crate::choice::ChoiceSrc::Card(crate::tables::CardId::Scavenge)
        | crate::choice::ChoiceSrc::Card(crate::tables::CardId::DaggerThrow)
        | crate::choice::ChoiceSrc::Card(crate::tables::CardId::Prepared)
        | crate::choice::ChoiceSrc::Card(crate::tables::CardId::Acrobatics)
        | crate::choice::ChoiceSrc::Card(crate::tables::CardId::HiddenDaggers)
        | crate::choice::ChoiceSrc::Card(crate::tables::CardId::Snap)
        | crate::choice::ChoiceSrc::Card(crate::tables::CardId::ToolsOfTheTrade)
        | crate::choice::ChoiceSrc::Relic(crate::tables::RelicId::GamblingChip) => 5,
        _ if allow_skip && (!is_multi || (min == 0 && selected_empty)) => 5,
        _ => 4,
    }
}

impl RunManager {
    /// Display ordinal used by teacher options.rs and trainer native_dagger.rs when opening a reward.
    pub fn replay_active_reward_index(&self) -> Option<usize> {
        let active = self.reward.active?;
        self.ordered_remaining_reward_indices()
            .iter()
            .position(|&index| index == active)
    }

    pub fn replay_choice_cards(&self) -> Option<(Vec<crate::card::Card>, bool)> {
        if let Some(combat) = self
            .combat
            .as_ref()
            .filter(|_| self.phase == RunPhase::Combat)
        {
            let choice = combat.pending_choice.as_ref()?;
            if choice.source == crate::combat::PileKind::Hand {
                return None;
            }
            return Some((
                combat
                    .choice_options
                    .iter()
                    .map(|&k| combat.cards[k as usize].clone())
                    .collect(),
                true,
            ));
        }
        let merged = !self
            .pending_run_choice
            .as_ref()
            .is_some_and(|choice| !choice.reward_cards.is_empty());
        self.observation_selector_cards()
            .map(|(cards, _, _)| (cards, merged))
    }

    pub fn replay_action_is_selected_choice(&self, action: RunAction) -> bool {
        if !matches!(action.kind, RunActionKind::Choose | RunActionKind::PickCard) {
            return false;
        }
        let Some(index) = action.index else {
            return false;
        };
        if self.phase == RunPhase::Combat {
            return self.combat.as_ref().is_some_and(|combat| {
                combat
                    .pending_choice
                    .as_ref()
                    .is_some_and(|_| combat.choice_selected.contains(&(index as u16)))
            });
        }
        self.pending_run_choice
            .as_ref()
            .is_some_and(|choice| choice.selected.contains(&index))
            || self
                .run_choice
                .as_ref()
                .is_some_and(|choice| choice.selected.contains(&index))
    }

    pub fn replay_action_target_index(&self, action: RunAction) -> Option<usize> {
        if self.phase != RunPhase::Combat {
            return None;
        }
        let combat = self.combat.as_ref()?;
        match action.kind {
            RunActionKind::PlayCard => {
                let Some(enemy_index) = action.target_index else {
                    return None;
                };
                let allies = 1 + combat.allies.len();
                Some(allies + enemy_index)
            }
            RunActionKind::UsePotion => {
                let id = action.potion_id?;
                match crate::tables::POTION_INFO[id.index()].target {
                    crate::tables::PotionTargetType::AnyEnemy => {
                        let enemy_index = action.target_index?;
                        Some(1 + combat.allies.len() + enemy_index)
                    }
                    crate::tables::PotionTargetType::Self_
                    | crate::tables::PotionTargetType::AnyPlayer => Some(0),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    pub fn replay_card_select_sub_kind(&self) -> i32 {
        if let Some(combat) = self
            .combat
            .as_ref()
            .filter(|_| self.phase == RunPhase::Combat)
        {
            let Some(choice) = combat.pending_choice.as_ref() else {
                return 0;
            };
            return match choice.source {
                crate::combat::PileKind::Hand => hand_choice_sub_kind(
                    choice.resolver.src,
                    choice.allow_skip,
                    choice.is_multi(),
                    choice.min,
                    combat.choice_selected.is_empty(),
                ),
                crate::combat::PileKind::Draw
                | crate::combat::PileKind::Discard
                | crate::combat::PileKind::Exhaust
                | crate::combat::PileKind::Play => 3,
                crate::combat::PileKind::None => 12,
            };
        }
        if let Some(choice) = self.pending_run_choice.as_ref() {
            if !choice.reward_cards.is_empty() {
                return if choice.wire_source.is_some_and(|source| {
                    source.starts_with("event.") || source.starts_with("event:")
                }) {
                    2
                } else {
                    12
                };
            }
            return match choice.effect {
                super::RunChoiceEffect::Upgrade | super::RunChoiceEffect::UpgradeAndDamage(_) => 7,
                super::RunChoiceEffect::Enchant { .. } => 9,
                super::RunChoiceEffect::Remove { .. }
                | super::RunChoiceEffect::RemoveAndLoseGold(_)
                | super::RunChoiceEffect::RemoveAndAddCard(_)
                | super::RunChoiceEffect::RemoveReward { .. }
                    if choice
                        .wire_source
                        .is_some_and(|source| source.starts_with("event.wood_carvings")) =>
                {
                    11
                }
                super::RunChoiceEffect::Remove { .. }
                | super::RunChoiceEffect::RemoveAndLoseGold(_)
                | super::RunChoiceEffect::RemoveAndAddCard(_)
                | super::RunChoiceEffect::RemoveReward { .. } => 10,
                super::RunChoiceEffect::Transform
                | super::RunChoiceEffect::TransformUpgrade
                | super::RunChoiceEffect::TransformMaul
                | super::RunChoiceEffect::TransformEventRng
                | super::RunChoiceEffect::TransformEventRngAndDamage(_)
                | super::RunChoiceEffect::AddCards => 8,
                _ => 11,
            };
        }
        match self.run_choice.as_ref().map(|choice| choice.kind) {
            Some(super::RunDeckChoiceKind::Smith { .. }) => 7,
            Some(super::RunDeckChoiceKind::ShopRemove { .. }) => 10,
            Some(super::RunDeckChoiceKind::Cook { .. }) => 11,
            None => 0,
        }
    }

    pub fn replay_generated_choice_ready_to_complete(&self) -> bool {
        self.pending_run_choice.as_ref().is_some_and(|choice| {
            !choice.reward_cards.is_empty() && choice.selected.len() >= choice.max_choices
        })
    }

    pub fn replay_pending_choice_confirmation_is_skip(&self) -> bool {
        if let Some(combat) = self
            .combat
            .as_ref()
            .filter(|_| self.phase == RunPhase::Combat)
        {
            return combat.pending_choice.as_ref().is_some_and(|choice| {
                choice.allow_skip
                    && (!choice.is_multi()
                        || (choice.min == 0 && combat.choice_selected.is_empty()))
            });
        }
        if let Some(choice) = self.pending_run_choice.as_ref() {
            return choice.allow_skip
                && (!choice.is_multi() || (choice.min_choices == 0 && choice.selected.is_empty()));
        }
        false
    }

    pub fn replay_has_pending_choice(&self) -> bool {
        match self.phase {
            RunPhase::Combat => self
                .combat
                .as_ref()
                .is_some_and(|combat| combat.pending_choice.is_some()),
            _ => self.pending_run_choice.is_some() || self.run_choice.is_some(),
        }
    }

    pub fn replay_treasure_phase(&self) -> i32 {
        if self.treasure_opened {
            2
        } else {
            1
        }
    }

    pub fn replay_is_card_reward_decision(&self) -> bool {
        self.phase == RunPhase::CardReward
            && self.reward.active.is_some_and(|index| {
                matches!(
                    self.reward.items.get(index).map(|item| &item.kind),
                    Some(super::RewardItemKind::Card { closed: false, .. })
                )
            })
    }

    pub fn replay_is_bundle_decision(&self) -> bool {
        self.phase == RunPhase::CardReward
            && self.reward.active.is_some_and(|index| {
                matches!(
                    self.reward.items.get(index).map(|item| &item.kind),
                    Some(super::RewardItemKind::CardBundles { .. })
                )
            })
    }

    pub fn replay_reward_is_nested(&self) -> bool {
        self.phase == RunPhase::CardReward
            && self.reward.active.is_some_and(|index| {
                matches!(
                    self.reward.items.get(index).map(|item| &item.kind),
                    Some(super::RewardItemKind::Card { closed: false, .. })
                        | Some(super::RewardItemKind::CardBundles { .. })
                )
            })
    }

    /// Public source ordinal used by the host's canonical action order.
    pub fn replay_action_source_index(&self, action: RunAction) -> Option<usize> {
        let reward = |index: Option<usize>| {
            if matches!(
                self.run_ctx().room_type,
                super::RoomType::Monster | super::RoomType::Elite | super::RoomType::Boss
            ) {
                return match index {
                    Some(index) => self.ordered_remaining_reward_indices().get(index).copied(),
                    None => self.reward.active,
                };
            }
            match index {
                Some(index) => self.ordered_remaining_reward_indices().get(index).copied(),
                None => self.reward.active,
            }
        };
        match action.kind {
            RunActionKind::EventChoice => {
                let id = action.event_option_id?;
                if self.current_act == 0
                    && self.run_ctx().total_floor == 1
                    && self.current_event.is_none()
                {
                    return self.neow.iter().position(|offer| offer.option_id == id);
                }
                self.current_event
                    .as_ref()?
                    .options
                    .iter()
                    .position(|option| option.option_id == id)
            }
            RunActionKind::RestOption => {
                let kind = action.rest_option?;
                self.rest
                    .options
                    .iter()
                    .position(|option| option.kind == kind)
            }
            RunActionKind::Move => {
                let coord = action.coord?;
                Some(coord.row as usize * 64 + coord.col as usize)
            }
            RunActionKind::PlayCard | RunActionKind::UsePotion | RunActionKind::DiscardPotion => {
                if action.kind == RunActionKind::PlayCard {
                    action.hand_index
                } else {
                    action.slot_index
                }
            }
            RunActionKind::Choose | RunActionKind::PickCard | RunActionKind::PickSpecialCard => {
                action.index
            }
            RunActionKind::PickCardBundle => action.index,
            RunActionKind::Skip if self.phase == RunPhase::CardReward => Some(0),
            RunActionKind::RerollCardReward => Some(1),
            RunActionKind::SacrificeCardReward => Some(2),
            RunActionKind::ConfirmChoice => Some(1),
            RunActionKind::Collect
            | RunActionKind::PickPotion
            | RunActionKind::PickRelicReward
            | RunActionKind::OpenReward => reward(action.reward_index),
            RunActionKind::RemoveCard => Some(
                self.shop.cards.len()
                    + self.shop.colorless_cards.len()
                    + self.shop.relics.len()
                    + self.shop.potions.len(),
            ),
            RunActionKind::BuyCard | RunActionKind::BuyRelic | RunActionKind::BuyPotion => {
                let index = action.index?;
                match action.kind {
                    RunActionKind::BuyCard => Some(index),
                    RunActionKind::BuyRelic => {
                        Some(self.shop.cards.len() + self.shop.colorless_cards.len() + index)
                    }
                    _ => Some(
                        self.shop.cards.len()
                            + self.shop.colorless_cards.len()
                            + self.shop.relics.len()
                            + index,
                    ),
                }
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::hand_choice_sub_kind;
    use crate::choice::ChoiceSrc;
    use crate::tables::CardId;

    #[test]
    fn selected_choice_actions_are_marked_for_host_driver_filtering() {
        let mut run = super::RunManager::new(7, crate::run::RunOptions::default());
        run.begin_run_card_choice(
            "test:selected_choice_filter",
            "Choose two",
            &[0, 1, 2],
            2,
            2,
            false,
            super::super::RunChoiceEffect::Duplicate,
            super::super::ChoiceResume::MapChoice,
        );
        run.resolve_run_choice(0).unwrap();
        let actions = run.available_actions();
        let selected = actions
            .iter()
            .find(|action| action.kind == super::RunActionKind::Choose && action.index == Some(0))
            .unwrap();
        let unselected = actions
            .iter()
            .find(|action| action.kind == super::RunActionKind::Choose && action.index == Some(1))
            .unwrap();
        assert!(run.replay_action_is_selected_choice(*selected));
        assert!(!run.replay_action_is_selected_choice(*unselected));
    }

    #[test]
    fn hand_choice_subkinds_distinguish_guards_from_thinking_ahead() {
        for card in [CardId::Purity, CardId::Guards] {
            assert_eq!(
                hand_choice_sub_kind(ChoiceSrc::Card(card), true, false, 1, true),
                4
            );
        }
        assert_eq!(
            hand_choice_sub_kind(ChoiceSrc::Card(CardId::ThinkingAhead), true, false, 1, true),
            5
        );
    }
}
