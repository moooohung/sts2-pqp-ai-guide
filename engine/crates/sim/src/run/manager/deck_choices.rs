//! Ordered deck selections, their effects and continuations.

use super::*;
use crate::run::{card_pools, tanx};

impl RunManager {
    pub(super) fn pending_run_choice_actions(&self, out: &mut Vec<RunAction>) {
        let Some(choice) = self.pending_run_choice.as_ref() else {
            return;
        };
        if choice.is_multi() {
            if choice.can_confirm() {
                let mut action = RunAction::new(RunActionKind::ConfirmChoice);
                action.prompt = Some(choice.prompt);
                action.selected_count = Some(choice.selected.len());
                out.push(action);
            }
        } else if choice.allow_skip {
            out.push(RunAction::new(RunActionKind::ConfirmChoice));
        }
        if choice.single_select && !choice.reward_cards.is_empty() {
            // BrainLeech.ShareKnowledge uses noncancelable CardSelectorPrefs(1),
            // whose default RequireManualConfirmation is false.
            for (i, card) in choice.reward_cards.iter().enumerate() {
                let mut action = RunAction::new(RunActionKind::PickCard);
                action.index = Some(i);
                action.card_id = Some(card.id);
                action.rarity = Some(card.rarity);
                action.upgraded = Some(card.upgraded);
                action.enchantment_0 = card.enchantments.first().map(|&(id, amount)| (id.name(), amount));
                action.enchantment_1 = card.enchantments.get(1).map(|&(id, amount)| (id.name(), amount));
                out.push(action);
            }
            return;
        }
        for (i, option) in choice.options.iter().enumerate() {
            if !choice.can_toggle(i) {
                continue;
            }
            let mut a = RunAction::new(RunActionKind::Choose);
            a.index = Some(i);
            a.card_id = Some(option.card_id);
            a.source_pile = Some(option.source_pile);
            a.selected = Some(choice.selected.contains(&i));
            out.push(a);
        }
    }

    pub(super) fn run_choice_actions(&self, out: &mut Vec<RunAction>) {
        let Some(choice) = self.run_choice.as_ref() else {
            return;
        };
        // Cook's NDeckCardSelectScreen opens its preview at MaxSelect (2), covering the grid.
        if matches!(choice.kind, RunDeckChoiceKind::Cook { .. }) && choice.selected.len() >= 2 {
            let mut confirm = RunAction::new(RunActionKind::ConfirmChoice);
            confirm.prompt = Some("Choose 2 cards to cook away");
            confirm.selected_count = Some(choice.selected.len());
            out.push(confirm);
            return;
        }
        let run = self.run_ctx();
        for (option_index, &deck_index) in choice.candidates.iter().enumerate() {
            let selected = choice.selected.contains(&deck_index);
            let Some(card) = run.deck.get(deck_index) else {
                continue;
            };
            let mut a = RunAction::new(RunActionKind::Choose);
            a.index = Some(option_index);
            a.card_id = Some(card.id);
            a.source_pile = Some("deck");
            a.selected = Some(selected);
            out.push(a);
        }
    }

    pub(super) fn take_run_choice(&mut self, option_index: usize) -> Result<(), &'static str> {
        let choice = self.run_choice.as_ref().ok_or("no run choice")?;
        let deck_index = *choice
            .candidates
            .get(option_index)
            .ok_or("invalid run choice index")?;
        let kind = choice.kind;
        match kind {
            RunDeckChoiceKind::Smith { rest_option } => {
                let _ = self.run_ctx_mut().upgrade_deck_card(deck_index);
                self.finish_rest_option(rest_option);
            }
            RunDeckChoiceKind::ShopRemove { gold_spent } => {
                if deck_index >= self.run_ctx().deck.len() {
                    return Err("invalid removal card");
                }
                self.run_ctx_mut().remove_run_deck_card(deck_index);
                self.run_ctx_mut().gold -= gold_spent;
                self.run_choice = None;
                self.shop.removal_used = true;
                self.shop_removals_used += 1;
                let _ = shop::post_purchase(self.run_ctx_mut(), gold_spent);
            }
            RunDeckChoiceKind::Cook { .. } => {
                let choice = self.run_choice.as_mut().expect("run choice");
                if choice.selected.len() >= 2 {
                    return Err("cook preview covers the grid");
                }
                if let Some(position) = choice.selected.iter().position(|x| *x == deck_index) {
                    choice.selected.remove(position);
                } else {
                    choice.selected.push(deck_index);
                }
            }
        }
        Ok(())
    }

    pub(super) fn confirm_run_choice(&mut self) -> Result<(), &'static str> {
        let choice = self.run_choice.as_ref().ok_or("no run choice")?;
        let RunDeckChoiceKind::Cook { rest_option } = choice.kind else {
            return Err("choice cannot be confirmed");
        };
        if choice.selected.len() != 2 {
            return Err("cook requires two cards");
        }
        let mut selected = choice.selected.clone();
        selected.sort_unstable_by(|a, b| b.cmp(a));
        for deck_index in selected {
            if deck_index >= self.run_ctx().deck.len() {
                return Err("invalid cooked card");
            }
            self.run_ctx_mut().remove_run_deck_card(deck_index);
        }
        self.run_ctx_mut().max_hp += rest::COOK_MAX_HP_GAIN;
        self.run_ctx_mut().hp += rest::COOK_MAX_HP_GAIN;
        self.finish_rest_option(rest_option);
        Ok(())
    }

    pub(super) fn begin_run_card_choice(
        &mut self,
        source: &'static str,
        prompt: &'static str,
        candidate_indices: &[usize],
        min_choices: usize,
        max_choices: usize,
        allow_skip: bool,
        effect: RunChoiceEffect,
        resume: ChoiceResume,
    ) {
        assert!(!source.is_empty(), "selector site must have a stable name");
        let run = self.run_ctx();
        let options = candidate_indices
            .iter()
            .filter_map(|&i| run.deck.get(i))
            .map(|card| RunChoiceCard {
                instance_id: card.instance_id,
                card_id: card.id,
                source_pile: "deck",
            })
            .collect();
        self.pending_run_choice = Some(RunCardChoice {
            wire_source: Some(source),
            prompt,
            options,
            selected: Vec::new(),
            free_slots: Vec::new(),
            min_choices,
            max_choices,
            allow_skip,
            single_select: min_choices == 1 && max_choices == 1,
            effect,
            resume,
            reward_cards: Vec::new(),
        });
        self.phase = RunPhase::CardReward;
    }

    pub(super) fn upgradable_deck_indices(&mut self) -> Vec<usize> {
        let len = self.run_ctx().deck.len();
        let mut out = Vec::new();
        for i in 0..len {
            if self.run_ctx_mut().is_deck_card_upgradable(i) {
                out.push(i);
            }
        }
        out
    }

    pub(super) fn removable_deck_indices(&self) -> Vec<usize> {
        Self::removable_card_indices(&self.run_ctx().deck)
    }

    pub(in crate::run) fn removable_card_indices(cards: &[Card]) -> Vec<usize> {
        let mut curses = Vec::new();
        let mut others = Vec::new();
        for (i, card) in cards.iter().enumerate() {
            // r7 CardInstance.is_removable: Ascender's Bane and quest cards are fixed.
            if card.id == CardId::AscendersBane || card.card_type == CardType::Quest
                || card.has_kw(KW_ETERNAL) {
                continue;
            }
            if card.card_type == CardType::Curse {
                curses.push(i);
            } else {
                others.push(i);
            }
        }
        curses.extend(others);
        curses
    }

    pub(super) fn transformable_deck_indices(&self) -> Vec<usize> {
        self.run_ctx()
            .deck
            .iter()
            .enumerate()
            .filter_map(|(i, card)| {
                (card.id != CardId::AscendersBane && card.card_type != CardType::Quest
                    && !card.has_kw(KW_ETERNAL)).then_some(i)
            })
            .collect()
    }

    pub(super) fn confirm_pending_run_choice(&mut self) -> Result<(), &'static str> {
        let Some(choice) = self.pending_run_choice.as_ref() else {
            return Err("no pending run choice");
        };
        if choice.is_multi() {
            if !choice.can_confirm() {
                return Err("confirm refused");
            }
            let selected = choice.selected.clone();
            let choice = self.pending_run_choice.take().unwrap();
            return self.apply_pending_run_choice(choice, &selected);
        }
        if !choice.allow_skip {
            return Err("confirm refused");
        }
        let choice = self.pending_run_choice.take().unwrap();
        self.apply_pending_run_choice(choice, &[])
    }

    /// EventSynchronizer.ChooseOrFinish (0.114.0) awaits the whole option, including its
    /// card selections, so a fault there finishes the event before it surfaces. An event
    /// combat moves the run to its combat room, whose rewards are outside the option.
    pub(super) fn apply_pending_run_choice(
        &mut self,
        choice: RunCardChoice,
        selected_indices: &[usize],
    ) -> Result<(), &'static str> {
        let in_event_option = self.run_ctx().room_type == RoomType::Event;
        self.apply_run_choice(choice, selected_indices)
            .inspect_err(|_| if in_event_option { self.finish_faulted_event() })
    }

    pub(super) fn apply_run_choice(
        &mut self,
        choice: RunCardChoice,
        selected_indices: &[usize],
    ) -> Result<(), &'static str> {
        // C# MorphicGrove.cs:47-50 / Astrolabe.cs:20-28 iterate the
        // selector's returned sequence. Membership-filtering options silently
        // reordered it and assigned RNG draws to the wrong original cards.
        // YummyCookie, TriBoomerang and WaterloggedScriptorium use the same
        // returned-order foreach. PaelsTooth's explicit stable Id.Entry sort
        // remains in paels_tooth_store_selected, not in this shared path.
        let selected_ids: Vec<u32> = selected_indices.iter()
            .map(|&index| choice.options[index].instance_id).collect();
        match choice.effect {
            RunChoiceEffect::StorePaelsTooth => {
                // Preserve the selector's returned order for stable equal-entry ties.
                let indices: Vec<_> = selected_indices.iter().filter_map(|&i| {
                    let id = choice.options.get(i)?.instance_id;
                    self.run_ctx().deck.iter().position(|c| c.instance_id == id)
                }).collect();
                self.run_ctx_mut().paels_tooth_store_selected(&indices);
            }
            RunChoiceEffect::RemoveReward { owner, reward_index } => {
                // RewardSynchronizer.DoUnsyncedCardRemoval: cancellation keeps
                // the reward; only a confirmed selection consumes it.
                if !selected_ids.is_empty() {
                    if owner == crate::combat::PLAYER {
                        self.run_ctx_mut().retain_run_deck_cards(|c| !selected_ids.contains(&c.instance_id));
                    } else {
                        self.combat.as_mut().ok_or("reward owner combat missing")?
                            .retain_player_deck_cards(owner,|c| !selected_ids.contains(&c.instance_id));
                    }
                    self.reward.items[reward_index].consumed = true;
                    self.reward.active = None;
                    self.advance_rewards();
                } else {
                    self.reward.active = None;
                    self.phase = RunPhase::CardReward;
                }
                return Ok(());
            }
            RunChoiceEffect::AddCards => {
                // C# CardSelectCmd returns the selected index sequence; EventModel
                // appends cards in that order, not their original grid order.
                for &index in selected_indices {
                    let card = choice.reward_cards.get(index).cloned()
                        .ok_or("invalid reward card selection")?;
                    self.add_card_instance_to_deck(card)?;
                }
            }
            RunChoiceEffect::Duplicate => {
                // DollysMirror.AfterObtained -> RunState.CloneCard -> Deck Add.
                // Preserve the selected instance's mutable card state, allocate
                // one fresh identity, then run ordinary deck-entry hooks.
                for instance_id in selected_ids {
                    let original=self.run_ctx().deck.iter()
                        .find(|c|c.instance_id==instance_id).cloned()
                        .ok_or("Dolly's Mirror selected card disappeared")?;
                    let iid=self.run_ctx_mut().new_card_id();
                    self.add_card_instance_to_deck(original.clone_with_id(iid))?;
                }
            }
            RunChoiceEffect::Upgrade => {
                for instance_id in selected_ids {
                    let Some(index) = self
                        .run_ctx()
                        .deck
                        .iter()
                        .position(|card| card.instance_id == instance_id)
                    else {
                        continue;
                    };
                    self.run_ctx_mut().upgrade_deck_card(index);
                }
            }
            RunChoiceEffect::UpgradeAndDamage(amount) => {
                for instance_id in selected_ids {
                    let Some(index) = self
                        .run_ctx()
                        .deck
                        .iter()
                        .position(|card| card.instance_id == instance_id)
                    else {
                        continue;
                    };
                    self.run_ctx_mut().upgrade_deck_card(index);
                }
                self.apply_event_effect(EventEffect::LoseHp(amount))?;
                if self.run_ctx().hp == 0 || self.unported.is_some() {
                    self.phase = if self.run_ctx().hp == 0 {
                        RunPhase::RunOver
                    } else {
                        RunPhase::CardReward
                    };
                    return Ok(());
                }
            }
            RunChoiceEffect::Remove { damage_after } => {
                if !selected_ids.is_empty() {
                    self.run_ctx_mut()
                        .deck
                        .retain(|card| !selected_ids.contains(&card.instance_id));
                }
                if damage_after > 0 {
                    // C# PrecariousShears.AfterObtained uses CreatureCmd.Damage.
                    self.apply_event_effect(EventEffect::LoseHp(damage_after))?;
                    if self.run_ctx().hp == 0 {
                        return Ok(());
                    }
                }
            }
            RunChoiceEffect::RemoveAndLoseGold(gold) => {
                if !selected_ids.is_empty() {
                    self.run_ctx_mut()
                        .deck
                        .retain(|card| !selected_ids.contains(&card.instance_id));
                }
                let run = self.run_ctx_mut();
                run.gold = (run.gold - gold.max(0)).max(0);
            }
            RunChoiceEffect::RemoveAndAddCard(card_id) => {
                if !selected_ids.is_empty() {
                    self.run_ctx_mut()
                        .deck
                        .retain(|card| !selected_ids.contains(&card.instance_id));
                }
                self.add_card_to_deck(card_id)?;
            }
            RunChoiceEffect::Transform => {
                for instance_id in selected_ids {
                    self.transform_deck_card(instance_id)?;
                }
            }
            RunChoiceEffect::TransformMaul=>{
                // Claws.cs:29-30 -> CardCmd.Transform(batch): every Maul is created and
                // every original leaves the Deck first; replacements are then appended
                // (Deck AddInternal has no index) in original pile order.
                let mut batch=Vec::new();
                for &instance in &selected_ids {
                    let index=self.run_ctx().deck.iter().position(|c|c.instance_id==instance)
                        .ok_or("Claws original missing")?;
                    let original=self.run_ctx().deck[index].clone();
                    let id=self.run_ctx_mut().new_card_id();
                    batch.push((index,tanx::maul(&original,id)?));
                }
                self.run_ctx_mut().retain_run_deck_cards(|c|!selected_ids.contains(&c.instance_id));
                batch.sort_by_key(|(index,_)|*index);
                for (_,replacement) in batch { self.add_card_instance_to_deck(replacement)?; }
            }
            RunChoiceEffect::TransformUpgrade => self.apply_astrolabe_choice(&selected_ids)?,
            RunChoiceEffect::TransformEventRng | RunChoiceEffect::TransformEventRngAndDamage(_) => {
                let mut event = self.current_event.take().ok_or("event transform missing state")?;
                for instance_id in selected_ids {
                    self.transform_deck_card_with_rng(instance_id, &mut event.rng)?;
                }
                self.current_event = Some(event);
                if let RunChoiceEffect::TransformEventRngAndDamage(amount) = choice.effect {
                    self.apply_event_effect(EventEffect::LoseHp(amount))?;
                }
            }
            RunChoiceEffect::Enchant { name, amount } => {
                for instance_id in selected_ids {
                    let Some(card) = self
                        .run_ctx_mut()
                        .deck
                        .iter_mut()
                        .find(|card| card.instance_id == instance_id)
                    else {
                        continue;
                    };
                    let next_amount = if let Some((_, value)) = card
                        .enchantments
                        .iter_mut()
                        .find(|(existing, _)| *existing == name)
                    {
                        *value += amount;
                        *value
                    } else {
                        amount
                    };
                    if !crate::card::enchant::apply_static_enchantment(card, name, next_amount) {
                        return Err("event enchantment capacity exceeded");
                    }
                }
            }
        }
        // C# StoneOfAllTime.Push draws only AFTER the enchant selection returns.
        if self.native_event_id() == Some(EventId::StoneOfAllTime) {
            self.current_event.as_mut().unwrap().rng.next_int_exclusive(0, 100);
        }
        self.phase = if self.run_ctx().hp <= 0 { RunPhase::RunOver } else { match choice.resume {
            ChoiceResume::MapChoice => RunPhase::MapChoice,
            ChoiceResume::Event => RunPhase::Event,
            ChoiceResume::Shop => RunPhase::Shop,
        }};
        if choice.resume == ChoiceResume::MapChoice {
            if !matches!(self.native_event_id(), Some(EventId::RanwidTheElder | EventId::WelcomeToWongos)) {
                if let Some(event)=&self.current_event {self.replay_event=Some(event.clone());}
                self.current_event = None;
            }
            if !self.reward_parents.is_empty() && self.phase != RunPhase::RunOver {
                self.after_rewards();
            } else if self.native_event_id() == Some(EventId::RanwidTheElder)
                && self.phase != RunPhase::RunOver {
                self.resume_ranwid_pickups()?;
            } else if self.native_event_id() == Some(EventId::WelcomeToWongos)
                && self.phase != RunPhase::RunOver {
                self.finish_wongo_purchase()?;
            }
        }
        if choice.resume == ChoiceResume::Event && self.phase == RunPhase::Event {
            self.resume_conveyor();
        }
        Ok(())
    }

    pub(super) fn transform_deck_card(&mut self, instance_id: u32) -> Result<(), &'static str> {
        let mut rng = self.run_ctx().rngs.transformations.clone();
        let result = self.transform_deck_card_with_rng(instance_id, &mut rng);
        self.run_ctx_mut().rngs.transformations = rng;
        result
    }

    pub(super) fn transform_deck_card_with_rng(
        &mut self,
        instance_id: u32,
        rng: &mut Rng,
    ) -> Result<(), &'static str> {
        self.transform_deck_card_with_rng_upgrade(instance_id, rng, None)
    }

    /// CardCmd.Transform: create every replacement before removal and deck
    /// entry callbacks, then .NET-sort by the captured removal-time pile index.
    pub(super) fn transform_deck_cards_batch(&mut self,ids:&[u32])->Result<(),&'static str>{
        let mut transformations=Vec::new();
        for &id in ids{
            let original=self.run_ctx().deck.iter().find(|c|c.instance_id==id).ok_or("transform original missing")?;
            let pool=card_pools::transformations(original,self.is_multiplayer())?;
            let owner=original.owner;
            let id_new=pool[self.run_ctx_mut().rngs.transformations.choice_index(pool.len())];
            let iid=self.run_ctx_mut().new_card_id();
            let mut card=Card::from_factory(id_new,false,iid).ok_or("transform factory")?;card.owner=owner;
            transformations.push((id,card,0usize));
        }
        for (id,_,index) in &mut transformations{
            *index=self.run_ctx().deck.iter().position(|c|c.instance_id==*id).ok_or("transform original missing")?;
            self.run_ctx_mut().deck.remove(*index);
        }
        let mut order:Vec<crate::card::KRef>=(0..transformations.len()).map(|i|i as crate::card::KRef).collect();
        crate::flow::dotnet_sort_indices(&mut order,|a,b|transformations[a as usize].2<transformations[b as usize].2);
        for i in order{self.add_card_instance_to_deck(transformations[i as usize].1.clone())?;}
        Ok(())
    }

    pub(super) fn transform_deck_card_with_rng_upgrade(
        &mut self,
        instance_id: u32,
        rng: &mut Rng,
        upgraded_instance_id: Option<u32>,
    ) -> Result<(), &'static str> {
        let Some(index) = self
            .run_ctx()
            .deck
            .iter()
            .position(|card| card.instance_id == instance_id)
        else {
            return Ok(());
        };
        let original = self.run_ctx().deck[index].clone();
        let candidates = card_pools::transformations(&original, self.is_multiplayer())?;
        if candidates.is_empty() {
            return Err("empty transform pool");
        }
        let pick = candidates[rng.choice_index(candidates.len())];
        let iid = upgraded_instance_id.unwrap_or_else(|| self.run_ctx_mut().new_card_id());
        let mut replacement = Card::from_factory(pick, false, iid).ok_or("transform card factory")?;
        replacement.owner = original.owner;
        if upgraded_instance_id.is_some() { shop::upgrade_template(self.run_ctx_mut(), &mut replacement); }
        self.run_ctx_mut().remove_run_deck_card(index);
        self.add_card_instance_to_deck(replacement)
    }

    pub(super) fn add_card_to_deck(&mut self, id: CardId) -> Result<(), &'static str> {
        let iid = self.run_ctx_mut().new_card_id();
        let card = Card::from_factory(id, false, iid).ok_or("card factory missing")?;
        self.add_card_instance_to_deck(card)
    }

    pub(super) fn add_card_instance_to_deck(&mut self, mut card: Card) -> Result<(), &'static str> {
        self.modify_card_being_added(&mut card)?;
        // CardPileCmd.Add(Deck): insertion stamps the current floor even for
        // clones carrying an older card's acquisition provenance.
        card.floor_added_to_deck=Some(self.run_ctx().total_floor);
        let run = self.run_ctx_mut();
        // Frozen run_state.py::add_card_instance_to_deck does not request a
        // reference template. Only operations that actually read it warm the cache.
        run.deck.push(card);
        run.after_run_deck_entry(run.deck.len() - 1);
        Ok(())
    }
}
