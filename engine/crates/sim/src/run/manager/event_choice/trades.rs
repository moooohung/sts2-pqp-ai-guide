use super::*;
use crate::run::{event_vars, events};

impl RunManager {
    pub(in crate::run::manager) fn event_relic_is_tradable(relic: &Relic) -> bool {
        let info = &RELIC_INFO[relic.id.index()];
        !relic.is_melted
            // RelicModel.IsTradable first excludes IsUsedUp. The other
            // IsUsedUp overrides are already excluded by rarity/pickup below.
            && !(matches!(relic.id, RelicId::MawBank | RelicId::LizardTail) && relic.flag1)
            && !info.upon_pickup
            && !info.spawns_pets
            && !matches!(
                info.rarity,
                RelicRarity::Starter | RelicRarity::Event | RelicRarity::Ancient
            )
    }

    pub(in crate::run::manager) fn initialize_relic_trader(&mut self) -> Result<(), &'static str> {
        let mut owned: Vec<usize> = self.run_ctx().relics.iter().enumerate()
            .filter_map(|(i, relic)| Self::event_relic_is_tradable(relic).then_some(i)).collect();
        // AbstractModel.CompareTo -> ModelId: canonical relic ID order,
        // then ListExtensions.StableShuffle's descending Fisher-Yates.
        owned.sort_by_key(|&i| self.run_ctx().relics[i].id.name());
        let mut event = self.current_event.take().ok_or("Relic Trader event missing")?;
        event.rng.shuffle(&mut owned);
        event.options.clear();
        event.relics.clear();
        if owned.is_empty() {
            event.options.push(EventOption::new("proceed", "Proceed", ""));
        } else {
            // CalculateVars evaluates OwnedRelics before NewRelics. Pull all
            // three, even if fewer than three owned relics can be offered.
            for _ in 0..3 { event.relics.push(self.pull_event_relic(&mut event.rng)); }
            for (index, (&owned_index, option)) in owned.iter().take(3)
                .zip(["trade_0", "trade_1", "trade_2"]).enumerate() {
                event.ints[index] = owned_index as i32;
                event.options.push(EventOption::new(option, ["Trade Relic 1","Trade Relic 2","Trade Relic 3"][index],
                    "Swap an owned relic for a new one"));
            }
        }
        self.current_event = Some(event);
        Ok(())
    }

    pub(in crate::run::manager) fn initialize_ranwid(&mut self) -> Result<(), &'static str> {
        let potions: Vec<_> = self.run_ctx().potions.iter().enumerate()
            .filter_map(|(i, p)| p.is_some().then_some(i)).collect();
        let relics: Vec<_> = self.run_ctx().relics.iter().enumerate()
            .filter_map(|(i, r)| Self::event_relic_is_tradable(r).then_some(i)).collect();
        let event = self.current_event.as_mut().ok_or("Ranwid event missing")?;
        // C# GenerateInitialOptions: NextItem(Potions), then NextItem(tradable
        // Relics), both in inventory order, NOT StableShuffle or ID order.
        event.ints[0] = if potions.is_empty() { -1 } else {
            potions[event.rng.choice_index(potions.len())] as i32
        };
        event.ints[1] = if relics.is_empty() { -1 } else {
            relics[event.rng.choice_index(relics.len())] as i32
        };
        event.options.replace([
            EventOption::new("potion", "Give a Potion", "Lose a potion, gain a relic"),
            EventOption::new("gold", "Give 100 Gold", "Lose 100g, gain a relic"),
            EventOption::new("relic", "Give a Relic", "Lose a relic, gain 2 relics"),
        ]);
        event.options[0].enabled = event.ints[0] >= 0;
        event.options[2].enabled = event.ints[1] >= 0;
        Ok(())
    }

    pub(in crate::run::manager) fn initialize_fake_merchant(&mut self) -> Result<(), &'static str> {
        let mut event = self.current_event.take().ok_or("Fake Merchant event missing")?;
        let mut relics = [
            (RelicId::FakeAnchor, "Fake Anchor"), (RelicId::FakeBloodVial, "Fake Blood Vial"),
            (RelicId::FakeHappyFlower, "Fake Happy Flower"), (RelicId::FakeLeesWaffle, "Fake Lee's Waffle"),
            (RelicId::FakeMango, "Fake Mango"), (RelicId::FakeOrichalcum, "Fake Orichalcum"),
            (RelicId::FakeSneckoEye, "Fake Snecko Eye"), (RelicId::FakeStrikeDummy, "Fake Strike Dummy"),
            (RelicId::FakeVenerableTeaSet, "Fake Venerable Tea Set"),
        ];
        event.rng.shuffle(&mut relics);
        event.options.clear();
        event.relics.clear();
        for (index, ((id, label), option)) in relics.into_iter().take(6)
            .zip(["buy_0", "buy_1", "buy_2", "buy_3", "buy_4", "buy_5"]).enumerate() {
            // MerchantRelicEntry.CalcCost: float32 multiplication, then Math.Round
            // ties-to-even. MerchantEntry.Cost/Wrapper apply NO price modifiers
            // and NO Courier restock in an EventRoom (only MerchantRoom).
            let factor = self.run_ctx_mut().rngs.shops.next_float_range(0.85, 1.15) as f32;
            let cost = (50.0_f32 * factor).round_ties_even() as i32;
            event.ints[index] = cost;
            event.relics.push(id);
            event.options.push(EventOption::new(option, label, "")
                .with_dynamic_description(events::EventDescription::FakeMerchantCost(cost)));
        }
        event.options.push(EventOption::new("leave", "Leave", ""));
        self.current_event = Some(event);
        self.refresh_event_option_locks();
        Ok(())
    }

    /// C# Owner.ExtraFields.WongoPoints: this visit's earnings, not saved total.
    pub fn wongo_points_earned(&self) -> i32 { self.wongo_points_earned }

    pub(in crate::run::manager) fn pull_wongo_relic(&mut self, rarity: usize) -> RelicId {
        self.prune_player_relic_bag();
        // GetAvailableDeque escalates on no matching shop-allowed entry;
        // disallowed-in-shop entries remain in the bag for non-shop pulls.
        for bucket in rarity..3 {
            if let Some(i) = self.relic_bags.player[0][bucket].iter()
                .position(|id| RELIC_INFO[id.index()].shops) {
                let id = self.relic_bags.player[0][bucket].remove(i);
                for bag in &mut self.relic_bags.shared { bag.retain(|other| *other != id); }
                return id;
            }
        }
        RelicId::Circlet
    }

    pub(in crate::run::manager) fn initialize_wongo(&mut self) -> Result<(), &'static str> {
        if !self.options.saved_wongo_points.is_some_and(|p| p >= 0) { return Ok(()); }
        let featured = self.pull_wongo_relic(2);
        let gold = self.run_ctx().gold;
        let event = self.current_event.as_mut().ok_or("Wongo event missing")?;
        event.relics.push(featured);
        event.options.replace([
            EventOption::new("bargain_bin", "Bargain Bin", "Common relic"),
            EventOption::new("featured", "Featured Item", "Rare relic"),
            EventOption::new("mystery", "Mystery Box", "Mystery ticket relic"),
            EventOption::new("leave", "Leave", "Downgrade a random upgraded card"),
        ]);
        for (option, cost) in event.options.iter_mut().zip([100, 200, 300]) {
            option.enabled = gold >= cost;
        }
        Ok(())
    }

    pub(in crate::run::manager) fn finish_wongo_purchase(&mut self) -> Result<(), &'static str> {
        if self.unported.is_some() || self.run_ctx().hp <= 0 { return Ok(()); }
        let points = self.current_event.as_ref().ok_or("Wongo continuation missing")?.ints[0];
        let saved = self.options.saved_wongo_points.ok_or("Wongo saved points missing")?;
        self.wongo_points_earned = points;
        if saved % 2000 + points >= 2000 {
            self.obtain_event_relic(RelicId::WongoCustomerAppreciationBadge)?;
        }
        self.current_event = None;
        self.phase = RunPhase::MapChoice;
        Ok(())
    }

    pub(in crate::run::manager) fn downgrade_wongo_card(&mut self, index: usize) -> Result<(), &'static str> {
        Self::downgrade_event_card(self.run_ctx_mut(), index)
    }

    pub(in crate::run) fn downgrade_event_card(run: &mut RunCtx, index: usize) -> Result<(), &'static str> {
        run.deck[index] = Self::downgrade_wongo_template(&run.deck[index])?;
        Ok(())
    }

    pub(crate) fn downgrade_wongo_template(old: &Card) -> Result<Card, &'static str> {
        // CardModel.DowngradeInternal resets dynamic vars/canonical cost/local
        // keywords, then runs AfterDowngraded -> Enchantment.ModifyCard ->
        // Affliction.AfterApplied. Neither ToMutable allocates a run card ID.
        let reference = Card::from_factory(old.id, true, 0).ok_or("Wongo upgraded reference missing")?;
        let base = Card::from_factory(old.id, false, 0).ok_or("Wongo downgrade factory missing")?;
        let damage_growth = if SELF_MUTATING_DAMAGE.contains(&old.id) {
            old.damage.unwrap_or(0) - reference.damage.unwrap_or(0)
        } else { 0 };
        let block_growth = if SELF_MUTATING_BLOCK.contains(&old.id) {
            old.var(VarKey::Block).or(old.block).unwrap_or(0)
                - reference.var(VarKey::Block).or(reference.block).unwrap_or(0)
        } else { 0 };
        let mut card = old.clone(); // identity, saved progress, modifiers, affliction and enchantment
        card.upgraded = false;
        card.repeat_upgrades = 0;
        card.damage = base.damage;
        card.block = base.block;
        card.vars = base.vars;
        card.keywords = base.keywords;
        card.set_base_energy_cost(base.original_cost); // retains local cost modifiers
        card.star_cost = base.star_cost;
        // Nine C# AfterDowngraded overrides. The additive damage/block families
        // retain the same saved growth also preserved by upgrade_deck_card.
        if SELF_MUTATING_DAMAGE.contains(&card.id) {
            card.damage = Some(card.damage.unwrap_or(0) + damage_growth);
            if let Some((_, value)) = card.vars.iter_mut().find(|(k,_)| *k == VarKey::Damage) {
                *value = card.damage.unwrap();
            }
        }
        if SELF_MUTATING_BLOCK.contains(&card.id) {
            card.block = Some(card.block.unwrap_or(0) + block_growth);
            if let Some((_, value)) = card.vars.iter_mut().find(|(k,_)| *k == VarKey::Block) {
                *value = card.block.unwrap();
            }
        }
        // SovereignBlade.AfterDowngraded sets absolute CurrentDamage/HitCount;
        // its forged repeat count is independent of the upgrade level.
        if card.id == CardId::SovereignBlade {
            card.damage = old.damage;
            for key in [VarKey::Damage, VarKey::HitCount] {
                if let (Some(value), Some((_, out))) = (old.var(key),
                    card.vars.iter_mut().find(|(k,_)| *k == key)) { *out = value; }
            }
        }
        let retained = old.current_upgrade_level() - 1;
        if retained > 0 {
            card.upgraded = true;
            card.damage = reference.damage;
            card.vars = reference.vars;
            for _ in 1..retained {
                card.repeat_upgrade();
            }
        }
        for &(name, amount) in &old.enchantments {
            if !crate::card::enchant::apply_static_enchantment(&mut card, name, amount) {
                return Err("Wongo enchantment capacity exceeded");
            }
        }
        // All concrete C# afflictions inherit AfflictionModel.AfterApplied's
        // no-op. Keep their instance/amount; do not replay combat application
        // effects such as adding Hex's Ethereal after canonical keyword reset.
        Ok(card)
    }

    pub(in crate::run::manager) fn resume_ranwid_pickups(&mut self) -> Result<(), &'static str> {
        // Each await Obtain must finish before the NEXT rarity roll / bag pull.
        if self.unported.is_some() || self.run_ctx().hp <= 0 { return Ok(()); }
        while self.current_event.as_ref().is_some_and(|e| e.ints[2] > 0) {
            if self.unported.is_some() || self.run_ctx().hp <= 0 { return Ok(()); }
            self.current_event.as_mut().unwrap().ints[2] -= 1;
            self.phase = RunPhase::MapChoice;
            self.reward = RewardState::default();
            let mut rng = std::mem::replace(&mut self.current_event.as_mut().unwrap().rng, Rng::new(0));
            let id = self.pull_event_relic(&mut rng);
            self.current_event.as_mut().unwrap().rng = rng;
            self.obtain_event_relic(id)?;
            if self.pending_run_choice.is_some() || self.phase == RunPhase::CardReward
                || self.phase == RunPhase::RunOver
                || self.unported.is_some() { return Ok(()); }
        }
        self.current_event = None;
        self.phase = RunPhase::MapChoice;
        Ok(())
    }

    pub(super) fn choose_relic_trader(&mut self, event: EventState, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        self.phase = RunPhase::MapChoice;
        self.unported = None;
        if option_id.is(EventOptionId::RelicTraderProceed) { return Ok(()); }
        let index = event.options.iter().position(|o| o.option_id == option_id)
            .ok_or("Relic Trader option missing")?;
        let owned_index = event.ints[index] as usize;
        // Player.RemoveRelicInternal removes the actual instance. C#
        // RelicModel.AfterRemoved is a no-op; no relic overrides it.
        self.run_ctx_mut().relics.remove(owned_index);
        self.obtain_event_relic(event.relics[index])?;
        Ok(())
    }

    pub(super) fn choose_fake_merchant(&mut self, mut event: EventState, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        if option_id.is(EventOptionId::FakeMerchantNFakeMerchantOnProceedButtonReleased) {
            self.phase = RunPhase::MapChoice;
            self.unported = None;
            return Ok(());
        }
        let index = event.options.iter().position(|o| o.option_id == option_id)
            .filter(|&i| i < event.relics.len()).ok_or("Fake Merchant purchase missing")?;
        let price = event.ints[index];
        self.apply_event_effect(EventEffect::LoseGold(price))?;
        self.obtain_event_relic(event.relics[index])?;
        // MerchantEntry.Wrapper clears this slot after pickup and then
        // invokes AfterItemPurchased (MawBank), even outside MerchantRoom.
        event.flags |= 1 << index;
        shop::post_purchase(self.run_ctx_mut(), price);
        self.current_event = Some(event);
        self.refresh_event_option_locks();
        Ok(())
    }

    pub(super) fn choose_welcome_to_wongos(&mut self, mut event: EventState, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        if option_id.is(EventOptionId::WelcomeToWongosInitialLeave) {
            let candidates: Vec<_> = self.run_ctx().deck.iter().enumerate()
                .filter_map(|(i,c)| c.upgraded.then_some(i)).collect();
            if !candidates.is_empty() {
                let i = candidates[event.rng.choice_index(candidates.len())];
                self.downgrade_wongo_card(i)?;
            }
            self.phase = RunPhase::MapChoice;
            return Ok(());
        }
        let (cost, points) = match option_id.id {
            EventOptionId::WelcomeToWongosInitialBargainBin => (event_vars::welcome_to_wongos::BARGAIN_BIN_COST, 32),
            EventOptionId::WelcomeToWongosInitialFeaturedItem => (event_vars::welcome_to_wongos::FEATURED_ITEM_COST, 16),
            EventOptionId::WelcomeToWongosInitialMysteryBox => (event_vars::welcome_to_wongos::MYSTERY_BOX_COST, 8),
            _ => return Err("invalid Wongo option"),
        };
        self.apply_event_effect(EventEffect::LoseGold(cost))?;
        let id = match option_id.id {
            EventOptionId::WelcomeToWongosInitialBargainBin => self.pull_wongo_relic(0),
            EventOptionId::WelcomeToWongosInitialFeaturedItem => event.relics[0],
            _ => RelicId::WongosMysteryTicket,
        };
        event.ints[0] = points;
        self.current_event = Some(event);
        self.phase = RunPhase::MapChoice;
        self.obtain_event_relic(id)?;
        if self.pending_run_choice.is_none() && self.phase != RunPhase::CardReward {
            self.finish_wongo_purchase()?;
        }
        Ok(())
    }

    pub(super) fn choose_ranwid_the_elder(&mut self, mut event: EventState, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        match option_id.id {
            EventOptionId::RanwidTheElderInitialPotion => {
                self.run_ctx_mut().potions[event.ints[0] as usize] = None;
                event.ints[2] = 1;
            }
            EventOptionId::RanwidTheElderInitialGold => {
                self.apply_event_effect(EventEffect::LoseGold(event_vars::ranwid_the_elder::GOLD))?;
                event.ints[2] = 1;
            }
            EventOptionId::RanwidTheElderInitialRelic => {
                // Same exact-instance removal path as Relic Trader;
                // RelicModel.AfterRemoved has no relic overrides.
                self.run_ctx_mut().relics.remove(event.ints[1] as usize);
                event.ints[2] = 2;
            }
            _ => return Err("invalid Ranwid option"),
        }
        self.current_event = Some(event);
        self.unported = None;
        self.resume_ranwid_pickups()
    }
}
