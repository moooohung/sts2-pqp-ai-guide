//! Reward screen actions, selection, rerolls and continuations.

use super::*;

impl RunManager {
    pub(super) fn reward_actions(&self, out: &mut Vec<RunAction>) {
        if self.awaiting_next_act {
            let mut a = RunAction::new(RunActionKind::Skip);
            a.transition = Some("next_act");
            out.push(a);
            return;
        }

        let active_card = self.reward.active.is_some_and(|index| {
            matches!(
                self.reward.items.get(index).map(|item| &item.kind),
                Some(RewardItemKind::Card { closed: false, .. })
                    | Some(RewardItemKind::CardBundles { .. })
            )
        });
        if !active_card {
            self.reward_container_actions(out);
        }

        let Some(active) = self.reward.active else {
            return;
        };
        let Some(item) = self.reward.items.get(active) else {
            return;
        };
        match &item.kind {
            RewardItemKind::Card {
                cards,
                closed: false,
                reroll,
                ..
            } => {
                if item.skippable {
                    out.push(RunAction::new(RunActionKind::Skip));
                }
                // C# CardRewardAlternative.Generate: Skip, then one-shot REROLL.
                if reroll.is_some() && self.run_ctx().owned_relics(crate::combat::PLAYER)
                    .any(|r| r.id == RelicId::Driftwood && r.enabled)
                {
                    out.push(RunAction::new(RunActionKind::RerollCardReward));
                }
                // Frozen r7 run_manager.py:_card_reward_alternatives and
                // relics/shop_event.py:PaelsWing add this one-shot alternative.
                if reroll.is_some() && self.run_ctx().owned_relics(crate::combat::PLAYER)
                    .any(|r| r.id == RelicId::PaelsWing && r.enabled)
                {
                    out.push(RunAction::new(RunActionKind::SacrificeCardReward));
                }
                for (i, card) in cards.iter().enumerate() {
                    let mut a = RunAction::new(RunActionKind::PickCard);
                    a.index = Some(i);
                    a.card_id = Some(card.id);
                    a.rarity = Some(card.rarity);
                    a.upgraded = Some(card.upgraded);
                    a.enchantment_0 = card.enchantments.first().map(|&(id, amount)| (id.name(), amount));
                    a.enchantment_1 = card.enchantments.get(1).map(|&(id, amount)| (id.name(), amount));
                    out.push(a);
                }
            }
            RewardItemKind::Potion(id) => {
                let mut skip = RunAction::new(RunActionKind::SkipPotion);
                skip.potion_id = Some(*id);
                out.push(skip);
                if self.can_procure_potion() {
                    let mut pick = RunAction::new(RunActionKind::PickPotion);
                    pick.potion_id = Some(*id);
                    out.push(pick);
                }
            }
            RewardItemKind::Relic(id) => {
                if item.skippable {
                    let mut skip = RunAction::new(RunActionKind::SkipRelic);
                    skip.relic_id = Some(*id);
                    out.push(skip);
                }
                let mut pick = RunAction::new(RunActionKind::PickRelicReward);
                pick.relic_id = Some(*id);
                out.push(pick);
            }
            RewardItemKind::CardBundles { bundles } => {
                for (i, bundle) in bundles.iter().enumerate() {
                    let mut action = RunAction::new(RunActionKind::PickCardBundle);
                    action.index = Some(i);
                    action.bundle_len = bundle.len() as u8;
                    for (slot, card) in bundle.iter().enumerate() {
                        action.bundle_card_ids[slot] = Some(card.id);
                        action.bundle_rarities[slot] = Some(card.rarity);
                        action.bundle_upgraded[slot] = card.upgraded;
                    }
                    out.push(action);
                }
            }
            RewardItemKind::Card { closed: true, .. } => {}
            RewardItemKind::Gold(_) | RewardItemKind::SpecialCard { .. }
                | RewardItemKind::CardRemoval { .. } => {}
        }
    }

    // run: run/run_manager.py:1393
    pub(super) fn reward_container_actions(&self, out: &mut Vec<RunAction>) {
        let active = self.reward.active;
        let ordered_indices = self.ordered_remaining_reward_indices();
        for (reward_index, item_index) in ordered_indices.iter().copied().enumerate() {
            let item = &self.reward.items[item_index];
            if Some(item_index) != active {
                match &item.kind {
                    // NRewardButton -> GoldReward.OnSelect claims this one reward.
                    RewardItemKind::Gold(_) => {
                        let mut action = RunAction::new(RunActionKind::Collect);
                        action.reward_index = Some(reward_index);
                        action.reward_type = Some("GOLD");
                        out.push(action);
                    }
                    RewardItemKind::Potion(id) if self.can_procure_potion() => {
                        let mut action = RunAction::new(RunActionKind::PickPotion);
                        action.reward_index = Some(reward_index);
                        action.reward_type = Some("POTION");
                        action.potion_id = Some(*id);
                        out.push(action);
                    }
                    RewardItemKind::Relic(id) => {
                        let mut action = RunAction::new(RunActionKind::PickRelicReward);
                        action.reward_index = Some(reward_index);
                        action.reward_type = Some("RELIC");
                        action.relic_id = Some(*id);
                        out.push(action);
                    }
                    RewardItemKind::Card { progress, .. } if self.card_reward_reopenable(progress) => {
                        let mut action = RunAction::new(RunActionKind::OpenReward);
                        action.reward_index = Some(reward_index);
                        action.reward_type = Some("CARD");
                        action.selected = Some(false);
                        out.push(action);
                    }
                    RewardItemKind::SpecialCard { card, .. } => {
                        let mut action = RunAction::new(RunActionKind::PickSpecialCard);
                        action.reward_index = Some(reward_index);
                        action.reward_type = Some("SPECIAL_CARD");
                        action.card_id = Some(card.id);
                        out.push(action);
                    }
                    RewardItemKind::CardRemoval { .. } => {
                        let mut action = RunAction::new(RunActionKind::OpenReward);
                        action.reward_index = Some(reward_index);
                        action.reward_type = Some("REMOVE_CARD");
                        action.selected = Some(false);
                        out.push(action);
                    }
                    RewardItemKind::Card { .. } | RewardItemKind::CardBundles { .. }
                        | RewardItemKind::Potion(_) => {}
                }
            }
        }
        if ordered_indices.iter().any(|&i| self.reward.items[i].skippable) {
            out.push(RunAction::new(RunActionKind::SkipRewards));
        }
    }

    /// GoldReward.OnSelect: PlayerCmd.GainGold for the owner, through
    /// ModifyGoldGained (BowlerHat, Ectoplasm) at the moment it is claimed.
    pub(super) fn collect_gold_reward(&mut self, reward_index: usize) -> Result<(), &'static str> {
        let index = self.remaining_reward_index(reward_index).ok_or("invalid reward index")?;
        let RewardItemKind::Gold(amount) = self.reward.items[index].kind else {
            return Err("reward is not a gold reward");
        };
        treasure::gain_gold(self.run_ctx_mut(), amount);
        self.reward.items[index].consumed = true;
        self.advance_rewards();
        Ok(())
    }

    pub(super) fn reroll_card_reward(&mut self) -> Result<(), &'static str> {
        if !self.run_ctx().owned_relics(crate::combat::PLAYER).any(|r| r.id == RelicId::Driftwood && r.enabled) {
            return Err("reroll requires Driftwood");
        }
        let active = self.reward.active.ok_or("no active card reward")?;
        let options = match &mut self.reward.items.get_mut(active).ok_or("invalid reward")?.kind {
            RewardItemKind::Card { closed: false, reroll, progress, .. } => {
                let options=reroll.take().ok_or("reward cannot reroll")?;
                // CardReward.cs Reroll: marks _hasBeenRerolled before Populate.
                progress.rerolls_used += 1;
                options
            }
            _ => return Err("no active card reward"),
        };
        // C# CardReward.Reroll clears its options and Populate regenerates with
        // RerollOptions. Keep the reward active and do not generate gold/potions.
        let cards = match options {
            CardRewardRerollOptions::CrystalSphere(rarity) => {
                let mut rng = self.reward.sphere_rng.take().ok_or("sphere reward RNG missing")?;
                let result = self.make_crystal_sphere_card_reward(&mut rng, rarity);
                self.reward.sphere_rng = Some(rng);
                match result?.kind {
                    RewardItemKind::Card { cards, .. } => cards,
                    _ => unreachable!(),
                }
            }
            CardRewardRerollOptions::FuturePotions { rarity, kind } =>
                self.generate_future_potion_cards(rarity, kind)?,
            CardRewardRerollOptions::EmptyPool => {
                // C# Kaleidoscope retains an empty reroll pool. CardFactory
                // consumes the base rarity roll, then throws for no allowed rarity.
                self.roll_base_card_rarity();
                self.unported = Some("CardReward reroll: empty retained card pool");
                return Ok(());
            }
            CardRewardRerollOptions::Uniform { character, count, rarity } => {
                let mut cards: ArrayVec<Card, 4> = self
                    .generate_uniform_cards(count, character, rarity, false, true)?
                    .into_iter()
                    .collect();
                self.apply_card_reward_relic_hooks(&mut cards, true);
                cards
            }
            CardRewardRerollOptions::Encounter(room) => {
                let mut cards = ArrayVec::new();
                let mut chosen = ArrayVec::new();
                for _ in 0..3 {
                    // CardReward.cs:101-102 retains the original creation options.
                    // DreamCatcher.cs:22 uses Encounter/RegularEncounter as well.
                    let rarity = self.roll_card_rarity(room);
                    let card = self.generate_reward_card(rarity, &chosen)
                        .ok_or("card reward generation failed")?;
                    chosen.push(card.id);
                    cards.push(card);
                }
                self.apply_encounter_reward_relic_hooks(&mut cards, room);
                cards
            }
            CardRewardRerollOptions::Noncombat {
                character, count, rarity, roll_upgrade, modify_pool,
            } => {
                let item = self.make_noncombat_card_reward_with_pool_modifications(
                    count, character, rarity, roll_upgrade, false, false, modify_pool)?;
                match item.kind {
                    RewardItemKind::Card { cards, .. } => cards,
                    _ => unreachable!(),
                }
            }
        };
        if let RewardItemKind::Card { cards: old, .. } = &mut self.reward.items[active].kind {
            *old = cards;
        }
        Ok(())
    }

    pub(super) fn pick_card(&mut self, index: usize) -> Result<(), &'static str> {
        let active = self.reward.active.ok_or("no active card reward")?;
        let card = match &self
            .reward
            .items
            .get(active)
            .ok_or("invalid active reward")?
            .kind
        {
            RewardItemKind::Card {
                cards,
                closed: false,
                ..
            } => cards
                .get(index)
                .cloned()
                .ok_or("invalid card reward index")?,
            _ => return Err("no active card reward"),
        };
        self.add_card_instance_to_deck(card)?;
        if let RewardItemKind::Card { progress, .. } = &mut self.reward.items[active].kind {
            // CardReward.cs OnSelect: successful Add -> chosenCardIds.Add.
            progress.cards_picked += 1;
        }
        let add_injury = self.reward.items[active].add_injury_after;
        self.reward.items[active].consumed = true;
        self.reward.active = None;
        if add_injury {
            self.add_card_to_deck(CardId::Injury)?;
        }
        self.advance_rewards();
        Ok(())
    }

    pub(super) fn pick_card_bundle(&mut self, index: usize) -> Result<(), &'static str> {
        let active = self.reward.active.ok_or("no active card bundle reward")?;
        let bundle = match &self
            .reward
            .items
            .get(active)
            .ok_or("invalid active reward")?
            .kind
        {
            RewardItemKind::CardBundles { bundles } => bundles
                .get(index)
                .cloned()
                .ok_or("invalid card bundle index")?,
            _ => return Err("no active card bundle reward"),
        };
        for card in bundle {
            self.add_card_instance_to_deck(card)?;
        }
        self.reward.items[active].consumed = true;
        self.reward.active = None;
        self.advance_rewards();
        Ok(())
    }

    pub(super) fn skip_card_reward(&mut self) -> Result<(), &'static str> {
        if self.awaiting_next_act {
            self.awaiting_next_act = false;
            return self.transition_next_act();
        }
        let active = self.reward.active.ok_or("no active card reward")?;
        let completes = self.reward.items[active].skip_completes;
        let add_injury = self.reward.items[active].add_injury_after;
        if completes {
            self.reward.items[active].consumed = true;
            self.reward.active = None;
            if add_injury {
                self.add_card_to_deck(CardId::Injury)?;
            }
            self.advance_rewards();
            return Ok(());
        }
        match &mut self
            .reward
            .items
            .get_mut(active)
            .ok_or("invalid active reward")?
            .kind
        {
            RewardItemKind::Card { closed, progress, .. } => {
                *closed = true;
                // CardReward.OnSelect returns false and unsubscribes OnRelicObtained.
                progress.ignores_obtained_relics = true;
                progress.screen_closes = progress.screen_closes.saturating_add(1);
            }
            _ => return Err("no active card reward"),
        }
        // Frozen r7 closes a generic card modal and leaves the reward in the
        // container. It is not consumed and may be reopened later.
        self.reward.active = None;
        Ok(())
    }

    pub(super) fn sacrifice_card_reward(&mut self) -> Result<(), &'static str> {
        let active = self.reward.active.ok_or("no active card reward")?;
        if !matches!(self.reward.items.get(active).map(|item| &item.kind),
            Some(RewardItemKind::Card { closed: false, reroll: Some(_), .. }))
        {
            return Err("no active card reward");
        }
        let relic_index = self.run_ctx().relics.iter().position(|relic|
            relic.owner == crate::combat::PLAYER && relic.id == RelicId::PaelsWing && relic.enabled)
            .ok_or("Paels Wing sacrifice unavailable")?;

        // Frozen r7 _do_card_reward_sacrifice calls CardReward.on_skipped,
        // then completes the reward before invoking PaelsWing.OnSacrifice.
        let add_injury = self.reward.items[active].add_injury_after;
        self.reward.items[active].consumed = true;
        self.reward.active = None;
        if add_injury {
            self.add_card_to_deck(CardId::Injury)?;
        }

        let obtain = {
            let relic = &mut self.run_ctx_mut().relics[relic_index];
            relic.counter += 1;
            relic.counter % 2 == 0
        };
        if !obtain {
            self.advance_rewards();
            return Ok(());
        }

        // PaelsWing.cs: pull the next owner relic from the Rewards RNG/front
        // of bag, then run the ordinary RelicCmd.Obtain pickup chain. Preserve
        // the remaining reward set across any nested pickup reward/selector.
        let id = self.pull_player_relic(None, false);
        let parent = std::mem::take(&mut self.reward);
        self.reward_parents.push((parent, false));
        let obtained = self.run_ctx().relics.len();
        self.obtain_event_relic(id)?;
        self.after_relic_obtained_during_rewards(obtained);
        if self.unported.is_none() && self.pending_run_choice.is_none()
            && self.reward.items.is_empty() && self.phase != RunPhase::RunOver
        {
            self.after_rewards();
        }
        Ok(())
    }

    pub(super) fn advance_rewards(&mut self) {
        if self.reward.active.is_some() {
            return;
        }
        // NRewardsScreen.cs:278-305 retains the other reward buttons;
        // NRewardButton.cs:215-220 requires another explicit selection.
        if (self.reward.stay_in_container || !self.options.legacy_reward_modals)
            && self.reward.items.iter().any(|item| !item.consumed)
        {
            self.phase = RunPhase::CardReward;
            return;
        }
        // r7 sts2_env/run/run_manager.py::_advance_post_combat_rewards iterates
        // (CardReward, CardBundlesReward, PotionReward, RelicReward) in this order.
        // Reward selection resumes the next queued modal. A closed card screen
        // stays in the RewardsSet container until explicitly reopened (CardReward).
        let next = self
            .reward
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| !item.consumed
                && !matches!(item.kind, RewardItemKind::Card { closed: true, .. } | RewardItemKind::Gold(_)
                    | RewardItemKind::SpecialCard { .. } | RewardItemKind::CardRemoval { .. }))
            .min_by_key(|(index, item)| (match item.kind {
                RewardItemKind::Card { .. } => 0,
                RewardItemKind::CardBundles { .. } => 1,
                RewardItemKind::Potion(_) => 2,
                RewardItemKind::Relic(_) => 3,
                RewardItemKind::Gold(_) | RewardItemKind::SpecialCard { .. }
                    | RewardItemKind::CardRemoval { .. } => unreachable!(),
            }, *index))
            .map(|(index, _)| index);
        let Some(index) = next else {
            if self.reward.items.iter().any(|item| !item.consumed) {
                self.phase = RunPhase::CardReward;
            } else {
                self.after_rewards();
            }
            return;
        };
        if let RewardItemKind::Card { closed, .. } = &mut self.reward.items[index].kind {
            *closed = false;
        }
        self.reward.active = Some(index);
        self.phase = RunPhase::CardReward;
    }

    pub(super) fn ordered_remaining_reward_indices(&self) -> Vec<usize> {
        let mut indices: Vec<usize> = self
            .reward
            .items
            .iter()
            .enumerate()
            .filter_map(|(index, item)| (!item.consumed).then_some(index))
            .collect();
        // RewardsSet.Rewards display order (GOLD=1, POTION=2, RELIC=3,
        // CARD/CARD_BUNDLE=5). Preserve backing indices because reward.active
        // stores an index into self.reward.items.
        indices.sort_by_key(|&index| {
            let order = match &self.reward.items[index].kind {
                RewardItemKind::Gold(_) => 1,
                RewardItemKind::Potion(_) => 2,
                RewardItemKind::Relic(_) => 3,
                RewardItemKind::SpecialCard { .. } => 4,
                RewardItemKind::CardRemoval { .. } => 7,
                RewardItemKind::Card { .. } | RewardItemKind::CardBundles { .. } => 5,
            };
            (order, index)
        });
        indices
    }

    /// TRAINING_CARD_REWARD_REOPENS, when RunOptions::limit_card_reward_reopens is set.
    pub(super) fn card_reward_reopenable(&self, progress: &CardRewardProgress) -> bool {
        !self.options.limit_card_reward_reopens || progress.screen_closes <= TRAINING_CARD_REWARD_REOPENS
    }

    pub(super) fn remaining_reward_index(&self, reward_index: usize) -> Option<usize> {
        self.ordered_remaining_reward_indices()
            .get(reward_index)
            .copied()
    }

    pub(super) fn open_reward(&mut self, reward_index: usize) -> Result<(), &'static str> {
        let index = self
            .remaining_reward_index(reward_index)
            .ok_or("invalid reward index")?;
        if let RewardItemKind::Card { progress, .. } = &self.reward.items[index].kind {
            if !self.card_reward_reopenable(progress) {
                return Err("card reward reopen limit reached");
            }
        }
        match &mut self.reward.items[index].kind {
            RewardItemKind::Card { closed, .. } => *closed = false,
            RewardItemKind::CardRemoval { owner } => {
                let owner = *owner;
                let deck = if owner == crate::combat::PLAYER {
                    &self.run_ctx().deck
                } else {
                    self.combat.as_ref().ok_or("reward owner combat missing")?.player_deck(owner)
                };
                let options = Self::removable_card_indices(deck).into_iter().map(|i| RunChoiceCard {
                    instance_id: deck[i].instance_id, card_id: deck[i].id, source_pile: "deck",
                }).collect::<Vec<_>>();
                self.reward.active = None;
                if options.is_empty() { return Ok(()); }
                // C# RewardSynchronizer.cs:317: cancelable, manual confirmation.
                self.pending_run_choice = Some(RunCardChoice {
                    wire_source: Some("reward.card_removal.open"),
                    prompt: "Choose a card to remove", options, selected: Vec::new(),
                    free_slots: Vec::new(), min_choices: 1, max_choices: 1, allow_skip: true, single_select: false,
                    effect: RunChoiceEffect::RemoveReward { owner, reward_index: index },
                    resume: ChoiceResume::MapChoice, reward_cards: Vec::new(),
                });
                self.phase = RunPhase::CardReward;
                return Ok(());
            }
            _ => return Err("reward is not a card reward"),
        }
        self.reward.active = Some(index);
        self.phase = RunPhase::CardReward;
        Ok(())
    }

    pub(super) fn pick_special_card(&mut self, reward_index: usize) -> Result<(), &'static str> {
        let index = self.remaining_reward_index(reward_index).ok_or("invalid reward index")?;
        let (owner, card) = match &self.reward.items[index].kind {
            RewardItemKind::SpecialCard { owner, card } => (*owner, card.clone()),
            _ => return Err("reward is not a special card"),
        };
        // C# SpecialCardReward.cs:77-80: Add to deck only on selection, using
        // the retained original mutable card, including its existing identity.
        if owner == crate::combat::PLAYER {
            self.add_card_instance_to_deck(card)?;
        } else {
            self.combat.as_mut().ok_or("reward owner combat missing")?.push_player_deck_card(owner,card);
        }
        self.reward.items[index].consumed = true;
        self.reward.active = None;
        self.advance_rewards();
        Ok(())
    }

    pub(super) fn skip_reward_set(&mut self) -> Result<(), &'static str> {
        if self.reward.items.iter().any(|item| !item.consumed)
            && !self.reward.items.iter().any(|item| !item.consumed && item.skippable)
        {
            return Err("rewards cannot be skipped");
        }
        // Proceed forfeits every unclaimed reward, gold included: the room exit runs
        // RewardsSetSynchronizer.BeforeLeavingRoom (RunManager.cs:970) -> SkipRewardsSet
        // -> OnSkipped, and GoldReward keeps the empty Reward.OnSkipped (Reward.cs:78).
        for item in &mut self.reward.items {
            item.consumed = true;
        }
        self.reward.active = None;
        self.after_rewards();
        Ok(())
    }

    pub(super) fn skip_active_reward(&mut self, relic: bool) -> Result<(), &'static str> {
        let active = self.reward.active.ok_or("no active reward")?;
        let valid = matches!(
            (
                &self
                    .reward
                    .items
                    .get(active)
                    .ok_or("invalid active reward")?
                    .kind,
                relic
            ),
            (RewardItemKind::Relic(_), true) | (RewardItemKind::Potion(_), false)
        );
        if !valid {
            return Err("active reward type mismatch");
        }
        if !self.reward.items[active].skippable {
            return Err("reward is mandatory");
        }
        self.reward.items[active].consumed = true;
        self.reward.active = None;
        self.advance_rewards();
        Ok(())
    }

    pub(super) fn pick_potion(&mut self, reward_index: Option<usize>) -> Result<(), &'static str> {
        let index = match reward_index {
            Some(index) => self
                .remaining_reward_index(index)
                .ok_or("invalid reward index")?,
            None => self.reward.active.ok_or("no potion reward")?,
        };
        let id = match self.reward.items.get(index).ok_or("invalid reward")?.kind {
            RewardItemKind::Potion(id) => id,
            _ => return Err("reward is not a potion reward"),
        };
        let run = self.run_ctx_mut();
        // PotionCmd.TryToProcure: Sozu's NotAllowed (checked before the belt) is not
        // TooFull, so PotionReward.OnSelect still takes the reward, with no potion.
        if run.has_owned_relic(crate::combat::PLAYER, RelicId::Sozu) {
        } else if let Some(slot) = run.potions.iter().position(Option::is_none) {
            run.potions[slot] = Some(id);
        } else if run.potions.len() < run.max_potion_slots as usize {
            run.potions.push(Some(id));
        } else {
            return Err("potion belt full");
        }
        self.reward.items[index].consumed = true;
        self.reward.active = None;
        self.advance_rewards();
        Ok(())
    }

    pub(super) fn pick_relic_reward(&mut self, reward_index: Option<usize>) -> Result<(), &'static str> {
        let index = match reward_index {
            Some(index) => self
                .remaining_reward_index(index)
                .ok_or("invalid reward index")?,
            None => self.reward.active.ok_or("no relic reward")?,
        };
        let id = match self.reward.items.get(index).ok_or("invalid reward")?.kind {
            RewardItemKind::Relic(id) => id,
            _ => return Err("reward is not a relic reward"),
        };
        // The marker identifies a Bones RewardsSet, NOT a particular relic's
        // selection order. C# waits for the entire mandatory set and its pickups.
        let bones_set = self.reward.items.iter().any(|item| item.neows_bones_final);
        let is_wax = self.reward.wax_relics;
        self.reward.items[index].consumed = true;
        self.reward.active = None;
        let final_curse = bones_set && self.reward.items.iter().all(|item| item.consumed);
        let parent = std::mem::take(&mut self.reward);
        self.reward_parents.push((parent, final_curse));
        let obtained=self.run_ctx().relics.len();
        self.obtain_event_relic(id)?;
        if is_wax {
            if let Some(relic) = self.run_ctx_mut().relics.get_mut(obtained) {
                relic.is_wax = true;
            }
        }
        self.after_relic_obtained_during_rewards(obtained);
        if self.unported.is_none() && self.pending_run_choice.is_none()
            && self.reward.items.is_empty() && self.phase != RunPhase::RunOver
        {
            self.after_rewards();
        }
        Ok(())
    }

    /// Player.RelicObtained -> CardReward.OnRelicObtained: each still-subscribed
    /// CardReward of the suspended reward sets runs the new relic's
    /// TryModifyCardRewardOptions(Late), e.g. an egg upgrading offered cards.
    pub(super) fn after_relic_obtained_during_rewards(&mut self, obtained: usize) {
        if self.unported.is_some() || self.run_ctx().relics.len() <= obtained { return; }
        for set in 0..self.reward_parents.len() {
            for item in 0..self.reward_parents[set].0.items.len() {
                let entry = &mut self.reward_parents[set].0.items[item];
                let RewardItemKind::Card { cards, progress, .. } = &mut entry.kind else { continue };
                if entry.consumed || progress.ignores_obtained_relics { continue; }
                let mut offered = std::mem::take(cards);
                self.apply_card_reward_relic_hooks_of(&mut offered, true, Some(obtained));
                if let RewardItemKind::Card { cards, .. } = &mut self.reward_parents[set].0.items[item].kind {
                    *cards = offered;
                }
            }
        }
    }

    pub(super) fn after_rewards(&mut self) {
        if let Some((parent, final_curse)) = self.reward_parents.pop() {
            if final_curse {
                if let Err(reason) = self.add_neows_bones_curse() {
                    self.unported = Some(reason);
                    return;
                }
            }
            self.reward = parent;
            self.advance_rewards();
            return;
        }
        if self.native_event_id() == Some(EventId::RanwidTheElder) {
            if let Err(reason) = self.resume_ranwid_pickups() { self.unported = Some(reason); }
            return;
        }
        if self.native_event_id() == Some(EventId::WelcomeToWongos) {
            if let Err(reason) = self.finish_wongo_purchase() { self.unported = Some(reason); }
            return;
        }
        let room = self.run_ctx().room_type;
        if self.current_event.as_ref().is_some_and(|e| e.id == EventId::EndlessConveyor) {
            self.resume_conveyor();
            self.phase = RunPhase::Event;
            return;
        }
        if self.current_event.as_ref().is_some_and(|e| e.id == EventId::WarHistorianRepy) {
            self.phase = RunPhase::Event;
            return;
        }
        if room == RoomType::Shop {
            self.phase = RunPhase::Shop;
            return;
        }
        if room == RoomType::RestSite && self.reward_returns_to_rest {
            self.reward_returns_to_rest = false;
            self.phase = RunPhase::RestSite;
            return;
        }
        self.reward_returns_to_rest = false;
        if room == RoomType::Boss {
            if self.current_act + 1 < self.acts.len() {
                self.awaiting_next_act = true;
                self.phase = RunPhase::CardReward;
            } else {
                let map = self.acts[self.current_act].map.as_ref().unwrap();
                // NRewardsScreen.OnProceedButtonPressed: the second boss is
                // reached only from the first boss's actual map coordinate.
                // A coordinate-free `room boss` must enter TheArchitect.
                if map.second_boss.is_some() && self.run_ctx().coord.is_some()
                    && self.current_point == map.boss {
                    self.phase = RunPhase::MapChoice;
                } else {
                    self.phase = RunPhase::Event;
                    // TheArchitect.cs:201-303: initial (zero-win profile)
                    // dialogue lengths. LoadDialogue:310-315 draws even for
                    // the single eligible dialogue; no run RNG is consumed.
                    let mut event = EventState::new(EventId::TheArchitect,
                        Rng::new(self.master_seed.wrapping_add(crate::rng::deterministic_hash64("THE_ARCHITECT"))));
                    event.rng.choice_index(1);
                    event.ints[0] = match self.character {
                        Character::Silent => 1,
                        Character::Ironclad | Character::Necrobinder => 2,
                        _ => 3,
                    };
                    event.options.push(EventOption::new(
                        if event.ints[0] > 1 { "advance" } else { "proceed" }, "Continue", ""));
                    self.current_event = Some(event);
                    self.unported = None;
                }
            }
        } else {
            self.phase = RunPhase::MapChoice;
        }
    }
}
