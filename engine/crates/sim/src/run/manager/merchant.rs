//! Entering the solo shop, purchases and removal.

use super::*;

impl RunManager {
    pub(super) fn shop_actions(&self, out: &mut Vec<RunAction>) {
        out.push(RunAction::new(RunActionKind::LeaveShop));
        self.out_of_combat_potion_actions(out);
        let gold = self.run_ctx().gold;
        for (index, entry) in self
            .shop
            .cards
            .iter()
            .chain(self.shop.colorless_cards.iter())
            .enumerate()
        {
            let Some(card) = entry.card.as_ref() else {
                continue;
            };
            if gold < entry.price {
                continue;
            }
            let mut a = RunAction::new(RunActionKind::BuyCard);
            a.index = Some(index);
            a.price = Some(entry.price);
            a.card_id = Some(card.id);
            a.rarity = Some(card.rarity);
            a.card_type_name = Some(entry.card_type);
            a.upgraded = Some(card.upgraded);
            a.on_sale = Some(entry.on_sale);
            a.enchantment_0 = card.enchantments.first().map(|&(id, amount)| (id.name(), amount));
            a.enchantment_1 = card.enchantments.get(1).map(|&(id, amount)| (id.name(), amount));
            out.push(a);
        }
        for (index, entry) in self.shop.relics.iter().enumerate() {
            if gold < entry.price || entry.price >= shop::SOLD_OUT {
                continue;
            }
            let mut a = RunAction::new(RunActionKind::BuyRelic);
            a.index = Some(index);
            a.price = Some(entry.price);
            a.relic_id = Some(entry.relic_id);
            a.relic_rarity = Some(entry.rarity);
            out.push(a);
        }
        for (index, entry) in self.shop.potions.iter().enumerate() {
            // A failed TryToProcure is not a purchasable policy action,
            // just as an unaffordable/out-of-stock entry is not one.
            if gold < entry.price || entry.price >= shop::SOLD_OUT
                || !self.can_buy_shop_potion()
            {
                continue;
            }
            let mut a = RunAction::new(RunActionKind::BuyPotion);
            a.index = Some(index);
            a.price = Some(entry.price);
            a.potion_id = Some(entry.potion_id);
            a.potion_rarity = Some(entry.rarity);
            out.push(a);
        }
        if !self.shop.removal_used
            && gold >= self.shop.removal_cost
            && !rest::removable_indices(self.run_ctx()).is_empty()
        {
            let mut a = RunAction::new(RunActionKind::RemoveCard);
            a.price = Some(self.shop.removal_cost);
            out.push(a);
        }
    }

    pub(super) fn foul_potion_shop_actions(&self, out: &mut Vec<RunAction>) {
        for (slot, potion) in self.run_ctx().potions.iter().copied().enumerate() {
            if potion != Some(PotionId::Foulpotion) {
                continue;
            }
            let mut a = RunAction::new(RunActionKind::UsePotion);
            a.slot_index = Some(slot);
            a.potion_id = Some(PotionId::Foulpotion);
            out.push(a);
        }
    }

    pub(in crate::run) fn can_buy_shop_potion(&self)->bool {
        self.can_procure_potion()
            && !self.run_ctx().has_owned_relic(crate::combat::PLAYER, RelicId::Sozu)
    }

    pub(super) fn buy_shop_card(&mut self, index: usize) -> Result<(), &'static str> {
        let entry = self
            .shop
            .cards
            .iter()
            .chain(self.shop.colorless_cards.iter())
            .nth(index)
            .ok_or("invalid shop card index")?;
        let price = entry.price;
        let mut card = entry.card.clone().ok_or("shop card sold out")?;
        if self.run_ctx().gold < price {
            return Err("cannot afford shop card");
        }
        {
            let run = self.run_ctx_mut();
            run.gold -= price;
            card.instance_id = run.new_card_id();
            run.deck.push(card);
            // MerchantCardEntry.cs:130: CardPileCmd.Add(Deck) fires entry hooks.
            run.after_run_deck_entry(run.deck.len() - 1);
        }
        let refill = shop::post_purchase(self.run_ctx_mut(), price);
        if refill {
            let rarity_offset = self.card_rarity_offset as f64;
            let run = if let Some(combat) = self.combat.as_mut() {
                &mut combat.run
            } else {
                self.run.as_mut().expect("run context")
            };
            shop::refill_card(&mut self.shop, index, run, rarity_offset)?;
        } else if index < self.shop.cards.len() {
            self.shop.cards[index].card = None;
        } else {
            let i = index - self.shop.cards.len();
            let entry = self
                .shop
                .colorless_cards
                .get_mut(i)
                .ok_or("invalid shop card index")?;
            entry.card = None;
        }
        Ok(())
    }

    pub(super) fn buy_shop_relic(&mut self, index: usize) -> Result<(), &'static str> {
        let entry = *self
            .shop
            .relics
            .get(index)
            .ok_or("invalid shop relic index")?;
        if entry.price >= shop::SOLD_OUT {
            return Err("shop relic sold out");
        }
        if self.run_ctx().gold < entry.price {
            return Err("cannot afford shop relic");
        }
        self.remove_relic_from_bags(entry.relic_id)?;
        self.run_ctx_mut().gold -= entry.price;
        let pickup = shop::add_relic(self.run_ctx_mut(), entry.relic_id);
        // Membership halves the live cost of every remaining entry. For nonnegative
        // prices floor(floor(x)/2) == floor(x/2), even with Courier already active.
        if entry.relic_id == RelicId::MembershipCard {
            for e in self.shop.cards.iter_mut().chain(self.shop.colorless_cards.iter_mut()) {
                if e.card.is_some() { e.price /= 2; }
            }
            for e in &mut self.shop.relics { if e.price != shop::SOLD_OUT { e.price /= 2; } }
            for e in &mut self.shop.potions { if e.price != shop::SOLD_OUT { e.price /= 2; } }
            self.shop.removal_cost /= 2;
        }
        let refill = shop::post_purchase(self.run_ctx_mut(), entry.price);
        if refill {
            let run = if let Some(combat) = self.combat.as_mut() {
                &mut combat.run
            } else {
                self.run.as_mut().expect("run context")
            };
            shop::refill_relic(&mut self.shop, index, run, &mut self.relic_bags)?;
        } else {
            self.shop.relics[index].price = shop::SOLD_OUT;
        }
        if self.offer_nr_pickup(entry.relic_id)? {
            return Ok(());
        }
        if let Err(reason) = pickup {
            if entry.relic_id == RelicId::Orrery {
                // Orrery.cs AfterObtained: five independent 3-option CardRewards,
                // owner character pool, Other source, RegularEncounter rarity odds.
                self.reward = RewardState::default();
                self.reward.stay_in_container = true;
                for _ in 0..5 {
                    let reward = self.make_noncombat_card_reward(3, self.character.into(), None, true, false, false)?;
                    self.reward.items.push(reward);
                    if self.unported.is_some() { return Ok(()); }
                }
                self.phase = RunPhase::CardReward;
                return Ok(());
            }
            self.unported = Some(reason);
        }
        Ok(())
    }

    pub(super) fn buy_shop_potion(&mut self, index: usize) -> Result<(), &'static str> {
        let entry = *self
            .shop
            .potions
            .get(index)
            .ok_or("invalid shop potion index")?;
        if entry.price >= shop::SOLD_OUT {
            return Err("shop potion sold out");
        }
        if self.run_ctx().gold < entry.price {
            return Err("cannot afford shop potion");
        }
        // MerchantPotionEntry.OnTryPurchase first awaits TryToProcure.
        // FailureSpace/FailureForbidden returns before gold, stock, refill,
        // and AfterItemPurchased hooks; a direct failed attempt is a no-op.
        if !shop::procure_potion(self.run_ctx_mut(), entry.potion_id) {
            return Ok(());
        }
        self.run_ctx_mut().gold -= entry.price;
        let refill = shop::post_purchase(self.run_ctx_mut(), entry.price);
        if refill {
            let run = if let Some(combat) = self.combat.as_mut() {
                &mut combat.run
            } else {
                self.run.as_mut().expect("run context")
            };
            shop::refill_potion(&mut self.shop, index, run)?;
        } else {
            self.shop.potions[index].price = shop::SOLD_OUT;
        }
        Ok(())
    }

    pub(super) fn begin_shop_removal(&mut self) -> Result<(), &'static str> {
        if self.shop.removal_used || self.run_choice.is_some() {
            return Err("shop removal unavailable");
        }
        let price = self.shop.removal_cost;
        if self.run_ctx().gold < price {
            return Err("cannot afford card removal");
        }
        let candidates = rest::removable_indices(self.run_ctx());
        if candidates.is_empty() {
            return Err("no removable cards");
        }
        self.run_choice = Some(RunDeckChoice {
            kind: RunDeckChoiceKind::ShopRemove { gold_spent: price },
            candidates,
            selected: Vec::new(),
        });
        Ok(())
    }

    pub(super) fn enter_shop(&mut self, point_type: MapPointType) -> Result<(), &'static str> {
        self.run_choice = None;
        self.prune_player_relic_bag();
        let rarity_offset = self.card_rarity_offset as f64;
        let removals_used = self.shop_removals_used;
        let multiplayer = self.is_multiplayer();
        {
            let run = if let Some(combat) = self.combat.as_mut() {
                &mut combat.run
            } else {
                self.run.as_mut().expect("run context")
            };
            shop::generate(
                &mut self.shop,
                run,
                self.character,
                multiplayer,
                &mut self.relic_bags,
                rarity_offset,
                removals_used,
            )?;
            rest::after_room_entered(run, RoomType::Shop, point_type);
        }
        self.phase = RunPhase::Shop;
        self.unported = None;
        if self
            .run_ctx()
            .owned_relics(crate::combat::PLAYER)
            .any(|relic| relic.id == RelicId::LordsParasol && relic.enabled)
        {
            self.auto_purchase_shop_inventory()?;
        }
        Ok(())
    }

    pub(super) fn auto_purchase_shop_inventory(&mut self) -> Result<(), &'static str> {
        // LordsParasol iterates the original slots once. Courier may refill a
        // purchased slot, but the refill is not purchased again on this entry.
        let start=self.parasol_next_relic.take().unwrap_or(0);
        let card_count = if start==0 {self.shop.cards.len() + self.shop.colorless_cards.len()}else{0};
        for index in 0..card_count {
            let Some(mut card) = self
                .shop
                .cards
                .iter()
                .chain(self.shop.colorless_cards.iter())
                .nth(index)
                .and_then(|entry| entry.card.clone())
            else {
                continue;
            };
            {
                let run = self.run_ctx_mut();
                card.instance_id = run.new_card_id();
                run.deck.push(card);
                run.after_run_deck_entry(run.deck.len() - 1);
            }
            let refill = shop::post_purchase(self.run_ctx_mut(), 0);
            if refill {
                let rarity_offset = self.card_rarity_offset as f64;
                let run = if let Some(combat) = self.combat.as_mut() {
                    &mut combat.run
                } else {
                    self.run.as_mut().expect("run context")
                };
                shop::refill_card(&mut self.shop, index, run, rarity_offset)?;
            } else if index < self.shop.cards.len() {
                self.shop.cards[index].card = None;
            } else {
                let colorless = index - self.shop.cards.len();
                self.shop.colorless_cards[colorless].card = None;
            }
        }

        let relic_count = self.shop.relics.len();
        for index in start..relic_count {
            let entry = self.shop.relics[index];
            if entry.price >= shop::SOLD_OUT {
                continue;
            }
            self.remove_relic_from_bags(entry.relic_id)?;
            let pickup = shop::add_relic(self.run_ctx_mut(), entry.relic_id);
            let refill = shop::post_purchase(self.run_ctx_mut(), 0);
            if refill {
                let run = if let Some(combat) = self.combat.as_mut() {
                    &mut combat.run
                } else {
                    self.run.as_mut().expect("run context")
                };
                shop::refill_relic(&mut self.shop, index, run, &mut self.relic_bags)?;
            } else {
                self.shop.relics[index].price = shop::SOLD_OUT;
            }
            if self.offer_nr_pickup(entry.relic_id)? {
                if self.pending_run_choice.is_some()||self.phase==RunPhase::CardReward {
                    self.parasol_next_relic=Some(index+1);
                    return Ok(());
                }
            } else if let Err(reason) = pickup {
                self.unported.get_or_insert(reason);
            }
        }

        let potion_count = self.shop.potions.len();
        for index in 0..potion_count {
            let entry = self.shop.potions[index];
            if entry.price >= shop::SOLD_OUT {
                continue;
            }
            if !shop::procure_potion(self.run_ctx_mut(), entry.potion_id) {
                continue;
            }
            let refill = shop::post_purchase(self.run_ctx_mut(), 0);
            if refill {
                let run = if let Some(combat) = self.combat.as_mut() {
                    &mut combat.run
                } else {
                    self.run.as_mut().expect("run context")
                };
                shop::refill_potion(&mut self.shop, index, run)?;
            } else {
                self.shop.potions[index].price = shop::SOLD_OUT;
            }
        }

        if !self.shop.removal_used && self.run_choice.is_none() {
            let candidates = rest::removable_indices(self.run_ctx());
            if !candidates.is_empty() {
                self.run_choice = Some(RunDeckChoice {
                    kind: RunDeckChoiceKind::ShopRemove { gold_spent: 0 },
                    candidates,
                    selected: Vec::new(),
                });
            }
        }
        Ok(())
    }
}
