use super::MpPlayer;
use crate::{card::Card, tables::{CardRarity, PotionId, PotionRarity, RelicId, RoomType, POTION_INFO}};

/// A reward's own screen over NRewardsScreen. CardReward.OnSelect shows
/// NCardRewardSelectionScreen (CardReward.cs:164) and awaits its choice, so the
/// rewards screen's other buttons and proceed are not clickable until it closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RewardOverlay {
    /// The room's CardReward.
    Card,
    /// `extra_cards[i]`: a CombatRoom.ExtraRewards CardReward (RewardsSet.WithRewardsFromRoom).
    ExtraCard(usize),
    /// `card_removals[i]`: CardRemovalReward's deck removal screen.
    CardRemoval(usize),
}

#[derive(Clone, Debug, Default)]
pub struct PlayerRewards {
    /// One entry per GoldReward in RewardsSet order. Empty means no
    /// GoldReward was constructed; `[0]` is a real zero-gold offer.
    pub gold: Vec<i32>,
    pub potion: Option<PotionId>,
    pub cards: Vec<Card>,
    pub extra_cards: Vec<Option<Vec<Card>>>,
    /// CardReward.CanReroll (Driftwood.TryModifyRewardsLate) with the room whose
    /// CardCreationOptions.ForRoom a reroll repopulates from; one reroll each (CardReward.Reroll).
    pub card_reroll: Option<RoomType>,
    pub extra_card_reroll: Vec<Option<RoomType>>,
    /// The CardReward's card screen has closed once: OnSelect ends with
    /// Player.RelicObtained -= OnRelicObtained (CardReward.cs:264), so a relic obtained
    /// later no longer modifies its offer (`extra_card_unsubscribed[i]`: `extra_cards[i]`).
    pub card_unsubscribed: bool,
    pub extra_card_unsubscribed: Vec<bool>,
    /// Skips that closed the card screen, for crate::run::TRAINING_CARD_REWARD_REOPENS
    /// (`extra_card_closes[i]`: `extra_cards[i]`).
    pub card_closes: u8,
    pub extra_card_closes: Vec<u8>,
    pub extra_relics: Vec<Option<RelicId>>,
    pub extra_potions: Vec<Option<PotionId>>,
    pub special_cards: Vec<Option<Card>>,
    pub card_removals: Vec<bool>,
    /// Bit `i`: GoldReward `gold[i]` was claimed (GoldReward.OnSelect).
    pub gold_taken: u64,
    pub potion_taken: bool,
    pub card_taken: bool,
    pub completed: bool,
    pub overlay: Option<RewardOverlay>,
}

impl PlayerRewards {
    pub fn gold_claimed(&self, index: usize) -> bool {
        index < 64 && self.gold_taken >> index & 1 != 0
    }
    /// Unclaimed GoldReward amounts in RewardsSet order.
    pub fn unclaimed_gold(&self) -> impl Iterator<Item = (usize, i32)> + '_ {
        self.gold.iter().copied().enumerate().filter(|&(index, _)| !self.gold_claimed(index))
    }
    pub(super) fn claim_gold(&mut self, index: usize) -> Result<i32, &'static str> {
        let amount = *self.gold.get(index).ok_or("gold reward unavailable")?;
        if index >= 64 { return Err("unported gold reward count"); }
        if self.completed || self.gold_claimed(index) { return Err("gold reward already claimed"); }
        self.gold_taken |= 1 << index;
        Ok(amount)
    }
    /// RewardsSet.AllRewardsSuccessfullySelected: every reward of the set was selected,
    /// so RewardsSetSynchronizer.CompleteRewardsSetIfNecessary (RewardsSetSynchronizer.cs:240)
    /// has completed it and the screen's proceed forfeits nothing.
    pub fn all_selected(&self) -> bool {
        self.unclaimed_gold().next().is_none()
            && (self.potion.is_none() || self.potion_taken)
            && (self.cards.is_empty() || self.card_taken)
            && self.extra_cards.iter().all(Option::is_none)
            && self.extra_relics.iter().all(Option::is_none)
            && self.extra_potions.iter().all(Option::is_none)
            && self.special_cards.iter().all(Option::is_none)
            && self.card_removals.iter().all(|&removed| removed)
    }
    /// RewardsSet sorts Gold(1), Potion(2), Relic(3), SpecialCard(4), Card(5).
    /// Collected rewards remain in that list, so use lengths, not live counts.
    pub fn special_card_reward_index(&self, index: usize) -> Option<usize> {
        if self.completed { return None; }
        self.special_cards.get(index)?.as_ref()?;
        Some(self.gold.len()+usize::from(self.potion.is_some())
            +self.extra_potions.len()+self.extra_relics.len()+index)
    }
}

impl super::MpRun{
    /// The owner's RewardsSet while its NRewardsScreen buttons are clickable.
    pub(super) fn reward_buttons(&self,seat:usize)->Result<&PlayerRewards,&'static str>{
        let reward=self.rewards.as_ref().ok_or("rewards not offered")?.get(seat).ok_or("invalid reward owner")?;
        if reward.overlay.is_some(){return Err("a reward screen is open");}
        Ok(reward)
    }
    /// NRewardButton on the CardReward: CardReward.OnSelect (CardReward.cs:155-164) shows
    /// the retained cards with CardRewardAlternative.Generate; opening consumes no RNG.
    pub fn open_card_reward(&mut self,net:u64,seat:usize)->Result<(),&'static str>{
        self.roster.actor(net,seat)?;
        if self.phase!=super::MpPhase::Rewards{return Err("not at rewards");}
        let reward=self.reward_buttons(seat)?;
        if reward.completed||reward.card_taken||reward.cards.is_empty(){return Err("card reward unavailable");}
        if !self.card_reward_reopenable(reward,RewardOverlay::Card){return Err("card reward reopen limit reached");}
        self.rewards.as_mut().unwrap()[seat].overlay=Some(RewardOverlay::Card);
        Ok(())
    }
    /// NRewardButton on an extra CardReward (CombatRoom.ExtraRewards, RewardsSetIndex 5 like the
    /// room's): the same CardReward.OnSelect card screen as `open_card_reward`.
    pub fn open_extra_card_reward(&mut self,net:u64,seat:usize,reward:usize)->Result<(),&'static str>{
        self.roster.actor(net,seat)?;
        if self.phase!=super::MpPhase::Rewards{return Err("not at rewards");}
        let row=self.reward_buttons(seat)?;
        if row.completed||!row.extra_cards.get(reward).is_some_and(Option::is_some){return Err("extra card reward unavailable");}
        if !self.card_reward_reopenable(row,RewardOverlay::ExtraCard(reward)){return Err("card reward reopen limit reached");}
        self.rewards.as_mut().unwrap()[seat].overlay=Some(RewardOverlay::ExtraCard(reward));
        Ok(())
    }
    /// The cards of the owner's open NCardRewardSelectionScreen on the rewards screen.
    pub fn open_card_screen(&self,seat:usize)->Option<&[crate::card::Card]>{
        if self.phase!=super::MpPhase::Rewards{return None;}
        let reward=self.rewards.as_ref()?.get(seat)?;
        match reward.overlay? {
            RewardOverlay::Card=>Some(&reward.cards),
            RewardOverlay::ExtraCard(index)=>reward.extra_cards.get(index)?.as_deref(),
            RewardOverlay::CardRemoval(_)=>None,
        }
    }
    /// The open card screen's REROLL alternative (CardRewardAlternative.cs:48-55, offered while
    /// CanReroll): CardReward.Reroll clears CanReroll and the offer and Populate draws a new
    /// one from the retained options on the owner's Rewards RNG (CardReward.cs:118-136); the
    /// alternative is DoNothing, so the screen stays open on the new cards.
    pub fn card_screen_reroll(&self,seat:usize)->Option<RoomType>{
        self.open_card_screen(seat)?;
        let reward=self.rewards.as_ref()?.get(seat)?;
        match reward.overlay? {
            RewardOverlay::Card=>reward.card_reroll,
            RewardOverlay::ExtraCard(index)=>reward.extra_card_reroll.get(index).copied().flatten(),
            RewardOverlay::CardRemoval(_)=>None,
        }
    }
    /// Driftwood.TryModifyRewardsLate (Driftwood.cs:14-25, Hook.ModifyRewards in
    /// RewardsSet.GenerateWithoutOffering): CanReroll on every CardReward of the owner's set,
    /// the room's and each CombatRoom extra (`extra_rooms`, in `extra_cards` order).
    pub(super) fn driftwood_card_rerolls(&self,seat:usize,reward:&mut PlayerRewards,extra_rooms:&[RoomType]){
        let driftwood=self.roster.player(seat).is_some_and(|p|p.relics.iter().any(|r|r.id==RelicId::Driftwood&&r.enabled));
        reward.card_reroll=(driftwood&&!reward.cards.is_empty()).then_some(self.world.run.room_type);
        reward.extra_card_reroll=extra_rooms.iter().map(|&room|driftwood.then_some(room)).collect();
    }
    pub fn reroll_card_reward(&mut self,net:u64,seat:usize)->Result<(),&'static str>{
        self.roster.actor(net,seat)?;
        let room=self.card_screen_reroll(seat).ok_or("card reward cannot reroll")?;
        let (ascension,act)=(self.world.run.ascension,self.world.run.act_index);
        let mut next_id=self.roster.next_card_id;
        // CardReward.OptionCount: every multiplayer combat CardReward offers 3 (generate).
        let cards=generate_card_reward(self.roster.player_mut(seat).unwrap(),seat as u8,ascension,act,
            &mut next_id,3,room,&mut self.world.run.rngs.niche,true)?;
        self.roster.next_card_id=next_id;
        let reward=&mut self.rewards.as_mut().unwrap()[seat];
        match reward.overlay {
            Some(RewardOverlay::Card)=>{reward.cards=cards;reward.card_reroll=None;}
            Some(RewardOverlay::ExtraCard(index))=>{reward.extra_cards[index]=Some(cards);reward.extra_card_reroll[index]=None;}
            _=>unreachable!(),
        }
        Ok(())
    }
    /// The card screen's Skip alternative (CardRewardAlternative.cs:46,
    /// EndSelectionAndDoNotCompleteReward): OnSelect returns false (CardReward.cs:221-223),
    /// the screen closes and the CardReward stays on the rewards screen unselected, no
    /// longer subscribed to Player.RelicObtained (:264).
    pub fn skip_card_screen(&mut self,net:u64,seat:usize)->Result<(),&'static str>{
        self.roster.actor(net,seat)?;
        if self.open_card_screen(seat).is_none(){return Err("card screen not open");}
        let reward=&mut self.rewards.as_mut().unwrap()[seat];
        match reward.overlay.take(){
            Some(RewardOverlay::ExtraCard(index))=>{
                if reward.extra_card_unsubscribed.len()<=index{reward.extra_card_unsubscribed.resize(index+1,false);}
                reward.extra_card_unsubscribed[index]=true;
                if reward.extra_card_closes.len()<=index{reward.extra_card_closes.resize(index+1,0);}
                reward.extra_card_closes[index]=reward.extra_card_closes[index].saturating_add(1);
            }
            _=>{reward.card_unsubscribed=true;reward.card_closes=reward.card_closes.saturating_add(1);}
        }
        Ok(())
    }
    /// TRAINING_CARD_REWARD_REOPENS, once `limit_card_reward_reopens` was called.
    pub fn card_reward_reopenable(&self,reward:&PlayerRewards,offer:RewardOverlay)->bool{
        let closes=match offer{
            RewardOverlay::Card=>reward.card_closes,
            RewardOverlay::ExtraCard(index)=>reward.extra_card_closes.get(index).copied().unwrap_or(0),
            RewardOverlay::CardRemoval(_)=>0,
        };
        !self.limit_card_reward_reopens||closes<=crate::run::TRAINING_CARD_REWARD_REOPENS
    }
    pub(super) fn active_card_reward(&self,seat:usize)->Result<&PlayerRewards,&'static str>{
        match self.phase{
            super::MpPhase::Event=>self.event_card_reward_queues.get(seat).and_then(|q|q.first()),
            super::MpPhase::Rewards=>self.rewards.as_ref().and_then(|r|r.get(seat)),
            _=>None,
        }.ok_or("card reward not offered")
    }
    pub(super) fn active_card_reward_mut(&mut self,seat:usize)->Result<&mut PlayerRewards,&'static str>{
        match self.phase{
            super::MpPhase::Event=>self.event_card_reward_queues.get_mut(seat).and_then(|q|q.first_mut()),
            super::MpPhase::Rewards=>self.rewards.as_mut().and_then(|r|r.get_mut(seat)),
            _=>None,
        }.ok_or("card reward not offered")
    }
    /// PaelsWing.TryModifyCardRewardAlternatives adds SACRIFICE to the owner's card screen
    /// (PaelsWing.cs:73-81): the rewards screen's open card screen, or an event's card reward.
    pub fn card_reward_sacrifices(&self,net:u64,seat:usize)->Result<Vec<usize>,&'static str>{
        let p=self.roster.actor(net,seat)?;
        let open=match self.phase{
            super::MpPhase::Rewards=>self.open_card_screen(seat).is_some(),
            _=>self.active_card_reward(seat).is_ok_and(|r|!r.completed&&!r.card_taken&&!r.cards.is_empty()),
        };
        if !open{return Ok(Vec::new());}
        Ok(p.relics.iter().enumerate().filter_map(|(i,r)|
            (r.id==RelicId::PaelsWing&&r.enabled).then_some(i)).collect())
    }
    /// PaelsWing.cs:73-94: EndSelectionAndCompleteReward completes the CardReward on the open
    /// card screen; every second invocation obtains a populated relic immediately, not a
    /// skippable relic reward.
    pub fn sacrifice_card_reward(&mut self,net:u64,seat:usize,relic:usize)->Result<(),&'static str>{
        if !self.card_reward_sacrifices(net,seat)?.contains(&relic){return Err("card reward sacrifice unavailable");}
        let mut next=self.clone();
        let rewards_phase=next.phase==super::MpPhase::Rewards;
        match next.rewards.as_mut().filter(|_|rewards_phase).map(|r|&mut r[seat]) {
            Some(reward)=>{
                match reward.overlay.take(){
                    Some(RewardOverlay::ExtraCard(index))=>reward.extra_cards[index]=None,
                    _=>reward.card_taken=true,
                }
            }
            None=>next.active_card_reward_mut(seat)?.card_taken=true,
        }
        let r=&mut next.roster.player_mut(seat).unwrap().relics[relic];r.counter+=1;
        if r.counter%2==0{
            let id=next.pull_event_relic_from_front(seat)?;
            let obtained=next.attach_event_relic(seat,id)?;next.record_relic_seen(seat,id);
            // RelicCmd.Obtain raises Player.RelicObtained: the owner's other CardRewards still
            // subscribed react (CardReward.OnRelicObtained, CardReward.cs:139-153).
            next.after_reward_relic_obtained(seat,obtained)?;
        }
        if next.phase==super::MpPhase::Event{next.finish_event_card_reward(net,seat)?;}
        *self=next;Ok(())
    }
    /// Player.RelicObtained -> CardReward.OnRelicObtained, as in solo: the new
    /// relic's TryModifyCardRewardOptions(Late) edits this owner's pending
    /// generated CardRewards still subscribed (an egg claimed first upgrades the offer;
    /// a card screen closed before no longer reacts, CardReward.cs:264). The owner's queued
    /// event CardRewards (ColorfulPhilosophers.cs:59-63, Trial.cs:183, TheFutureOfPotions.cs:128,
    /// GlassEye.cs:30) subscribed in their constructor (CardReward.cs:104) as well, in
    /// construction order.
    pub(super) fn after_reward_relic_obtained(&mut self,seat:usize,obtained:usize)->Result<(),&'static str>{
        if self.roster.player(seat).is_none_or(|p|p.relics.len()<=obtained){return Ok(());}
        let room=Some(self.world.run.room_type);
        let mut next_id=self.roster.next_card_id;
        let player=self.roster.player_mut(seat).unwrap();
        let niche=&mut self.world.run.rngs.niche;
        let combat=self.rewards.as_mut().and_then(|rows|rows.get_mut(seat));
        let events=self.event_card_reward_queues.get_mut(seat).into_iter().flatten();
        for reward in combat.into_iter().chain(events).filter(|r|!r.completed) {
            if !reward.card_taken && !reward.card_unsubscribed && !reward.cards.is_empty() {
                apply_card_modifiers_of(player,Some(obtained),&mut reward.cards,&mut next_id,room,niche,true)?;
            }
            for (index,cards) in reward.extra_cards.iter_mut().enumerate() {
                let Some(cards)=cards else {continue};
                if reward.extra_card_unsubscribed.get(index).copied().unwrap_or(false) {continue;}
                apply_card_modifiers_of(player,Some(obtained),cards,&mut next_id,room,niche,true)?;
            }
        }
        self.roster.next_card_id=next_id;
        Ok(())
    }
    pub fn finish_event_card_reward(&mut self,net:u64,seat:usize)->Result<(),&'static str>{
        self.roster.actor(net,seat)?;
        if self.phase!=super::MpPhase::Event||self.event_card_reward_queues[seat].is_empty(){return Err("event card reward missing");}
        self.event_card_reward_queues[seat].remove(0);
        if self.event_card_reward_queues[seat].is_empty(){self.finish_event_seat(seat);}
        Ok(())
    }
}

// CardRarityOdds.Roll / RollWithoutChangingFutureOdds: every sum and
// accumulation is a C# float operation, including uncommon + rareThreshold.
pub(super) fn roll_card_rarity(offset: &mut f32, roll: f32, ascension: i32,
    room_type: RoomType) -> CardRarity {
    let (rare, uncommon) = match room_type {
        RoomType::Monster => (if ascension >= 7 { 0.0149f32 } else { 0.03f32 }, 0.37f32),
        RoomType::Elite => (if ascension >= 7 { 0.05f32 } else { 0.1f32 }, 0.4f32),
        RoomType::Boss => (1.0f32, 0.0f32),
        _ => unreachable!("card reward requires a combat room type"),
    };
    // CardRarityOdds.Roll ignores accumulated pity for BossEncounter, but
    // still consumes its roll and resets pity after the guaranteed rare.
    let rare_threshold = rare + if room_type == RoomType::Boss { 0.0 } else { *offset };
    let rarity = if roll < rare_threshold { CardRarity::Rare }
        else if roll < uncommon + rare_threshold { CardRarity::Uncommon }
        else { CardRarity::Common };
    *offset = if rarity == CardRarity::Rare { -0.05 } else {
        (*offset + if ascension >= 7 { 0.005 } else { 0.01 }).min(0.40)
    };
    rarity
}

/// Repeated PotionReward.Populate calls: each reward independently calls
/// CreateRandomPotionOutOfCombat, so every roll starts from the owner's full
/// unlocked potion pool and duplicate models across separate rewards are valid.
pub(super) fn generate_potions(player: &mut MpPlayer, count: usize)
    -> Result<Vec<PotionId>, &'static str> {
    let available = super::super::potion_pools::cards(player.character)
        .ok_or("reward potion owner pool")?;
    let mut potions = Vec::with_capacity(count);
    for _ in 0..count {
        let rarity = super::super::shop::roll_potion_rarity(&mut player.rngs.rewards);
        let candidates: Vec<_> = available.iter().enumerate()
            .filter_map(|(index, id)| (POTION_INFO[id.index()].rarity == rarity).then_some(index))
            .collect();
        if candidates.is_empty() { return Err("reward potion rarity pool"); }
        let candidate = candidates[player.rngs.rewards.choice_index(candidates.len())];
        potions.push(available[candidate]);
    }
    Ok(potions)
}

/// Same late reward-option pipeline as solo, with the recipient's inventory.
pub(super) fn apply_card_reward_modifiers(player: &mut MpPlayer, cards: &mut [Card],
    next_id: &mut u32, room:Option<RoomType>, niche:&mut crate::rng::Rng) -> Result<(), &'static str> {
    apply_card_creation_modifiers(player, cards, next_id, room, niche, true)
}

pub(super) fn apply_card_creation_modifiers(player: &mut MpPlayer, cards: &mut [Card],
    next_id: &mut u32, room:Option<RoomType>, niche:&mut crate::rng::Rng,
    is_reward: bool) -> Result<(), &'static str> {
    apply_card_modifiers_of(player, None, cards, next_id, room, niche, is_reward)
}

/// `only`: one inventory relic, as CardReward.OnRelicObtained invokes it.
fn apply_card_modifiers_of(player: &mut MpPlayer, only: Option<usize>, cards: &mut [Card],
    next_id: &mut u32, room:Option<RoomType>, _legacy_niche:&mut crate::rng::Rng,
    is_reward: bool) -> Result<(), &'static str> {
    let owner=cards.first().map(|c|c.owner).or_else(||player.relics.first().map(|r|r.owner))
        .ok_or("reward owner missing")?;
    let relics=match only { Some(index) => &mut player.relics[index..=index], None => &mut player.relics[..] };
    super::super::reward_modifiers::apply(relics,cards,owner,room,is_reward,next_id,&mut player.rngs.rewards,|card,next_id| {
        let owner=card.owner;
        let enchantments=card.enchantments.clone();
        *next_id+=1;
        let mut upgraded=Card::from_factory(card.id,true,*next_id).ok_or("egg reward upgrade factory")?;
        upgraded.owner=owner;
        for (name,amount) in enchantments {
            if !crate::card::enchant::apply_static_enchantment(&mut upgraded,name,amount) {
                return Err("unsupported reward upgrade enchantment");
            }
        }
        *card=upgraded;Ok(())
    })
}

/// RewardsSet.WithRewardsFromRoom rolls potion availability before Populate;
/// then gold, potion model, and interleaved card rarity/model/upgrade rolls.
pub(super) fn generate(player: &mut MpPlayer, owner: u8, ascension: i32, act_index: i32,
    next_id: &mut u32, gold_proportion: f64, room_type: RoomType, niche:&mut crate::rng::Rng) -> Result<PlayerRewards, &'static str> {
    // EncounterModel.Min/MaxGoldReward and PotionRewardOdds.Roll. Only
    // ordinary encounters scale gold by the surviving encounter proportion.
    if !matches!(room_type, RoomType::Monster | RoomType::Elite | RoomType::Boss) {
        return Err("unsupported multiplayer reward room type");
    }
    let (min_gold, max_gold) = super::super::treasure::encounter_gold_bounds(room_type, ascension);
    let potion_bonus = if room_type == RoomType::Elite { 0.25f32 * 0.5f32 } else { 0.0 };
    let drop = if player.relics.iter().any(|r| r.enabled && r.id == RelicId::WhiteBeastStatue) {
        true
    } else {
        let drop = (player.rngs.rewards.next_float(1.0) as f32) < player.potion_reward_odds + potion_bonus;
        player.potion_reward_odds += if drop { -0.1 } else { 0.1 };
        drop
    };
    let gold_proportion = if room_type == RoomType::Monster { gold_proportion as f32 } else { 1.0 };
    let low = (min_gold as f32 * gold_proportion).round_ties_even() as i64;
    let high = (max_gold as f32 * gold_proportion).round_ties_even() as i64;
    let gold = if gold_proportion > 0.0 {
        vec![player.rngs.rewards.next_int(low, high) as i32]
    } else { Vec::new() };
    let potion = if drop { generate_potions(player, 1)?.into_iter().next() } else { None };
    let cards = generate_card_reward(player, owner, ascension, act_index, next_id, 3, room_type,niche,true)?;
    Ok(PlayerRewards { gold, potion, cards, card_removals: Vec::new(), extra_cards: Vec::new(), extra_relics: Vec::new(), extra_potions: Vec::new(),
        special_cards: Vec::new(), card_reroll: None, extra_card_reroll: Vec::new(),
        card_unsubscribed: false, extra_card_unsubscribed: Vec::new(), card_closes: 0, extra_card_closes: Vec::new(),
        gold_taken: 0, potion_taken: false, card_taken: false, completed: false, overlay: None })
}

/// LastingCandy.TryModifyCardRewardOptions (LastingCandy.cs:101-145, an early modifier): in its
/// triggering combat (odd CombatRewardsSeen) the owner's combat card reward gains one Power
/// card not already offered. It is an Other-source creation: rarity rolled on the room's base
/// odds without touching the pity, then model and upgrade roll.
fn lasting_candy_power(player: &mut MpPlayer, owner: u8, ascension: i32, act_index: i32, next_id: &mut u32,
    room_type: RoomType, pool: &[crate::tables::CardId], cards: &mut Vec<Card>) -> Result<(), &'static str> {
    if !player.relics.iter().any(|r| r.enabled && r.id == RelicId::LastingCandy && r.counter > 0 && r.counter % 2 == 1) {
        return Ok(());
    }
    let powers: Vec<Card> = pool.iter().filter_map(|id| Card::from_factory(*id, false, 0))
        .filter(|c| c.card_type == crate::tables::CardType::Power).collect();
    let fresh: Vec<Card> = powers.iter().filter(|p| cards.iter().all(|c| c.id != p.id)).cloned().collect();
    let options = if fresh.is_empty() { powers } else { fresh };
    if options.is_empty() { return Ok(()); }
    let roll = player.rngs.rewards.next_float(1.0) as f32;
    let mut rarity = roll_card_rarity(&mut 0.0, roll, ascension, room_type);
    // CardFactory.GetNextAllowedRarity: promote an unavailable rarity, wrapping.
    let candidates = loop {
        let candidates: Vec<&Card> = options.iter().filter(|c| c.rarity == rarity).collect();
        if !candidates.is_empty() { break candidates; }
        rarity = match rarity { CardRarity::Common => CardRarity::Uncommon, CardRarity::Uncommon => CardRarity::Rare,
            _ => CardRarity::Common };
    };
    let id = candidates[player.rngs.rewards.choice_index(candidates.len())].id;
    let upgrade_roll = player.rngs.rewards.next_float(1.0);
    let scaling = if ascension >= 7 { 0.125 } else { 0.25 };
    let upgraded = upgrade_roll <= if rarity == CardRarity::Rare { 0.0 } else { act_index as f64 * scaling };
    *next_id += 1;
    let mut card = Card::from_factory(id, upgraded, *next_id).ok_or("reward card factory")?;
    card.owner = owner;
    cards.push(card);
    Ok(())
}

/// CardCreationOptions.GetPossibleCards after the owner's ModifyCardRewardCreationOptions
/// hooks: PrismaticGem unions every UnlockState.all character pool ahead of the reward's
/// own (unless it is colorless-only) and DingyRug appends Colorless; either relic order
/// yields the same pool sequence.
pub(super) fn card_reward_pool(player: &MpPlayer, character: crate::character::CardPool)
    -> Result<Vec<crate::tables::CardId>, &'static str> {
    use crate::character::CardPool;
    let owns = |id: RelicId| player.relics.iter().any(|r| r.enabled && r.id == id);
    let mut pool = Vec::new();
    if character != CardPool::Colorless && owns(RelicId::PrismaticGem) {
        for c in super::super::manager::orobas::CHARACTERS {
            pool.extend(super::super::card_pools::cards(c.into(), true)?);
        }
    } else {
        pool = super::super::card_pools::cards(character, true)?;
    }
    if owns(RelicId::DingyRug) {
        for card in super::super::card_pools::cards(CardPool::Colorless, true)? {
            if !pool.contains(&card) { pool.push(card); }
        }
    }
    Ok(pool)
}

/// CardCreationOptions.ForRoom for combat rewards. DreamCatcher explicitly
/// uses Monster odds. Unlike an Other-source reward, these update pity.
/// `from_combat`: a CombatRoom's CardReward (IsFromCombat), not DreamCatcher's rest-site one.
pub(super) fn generate_card_reward(player: &mut MpPlayer, owner: u8, ascension: i32,
    act_index: i32, next_id: &mut u32, count: usize, room_type: RoomType,niche:&mut crate::rng::Rng,
    from_combat: bool) -> Result<Vec<Card>, &'static str> {
    if !matches!(room_type, RoomType::Monster | RoomType::Elite | RoomType::Boss) {
        return Err("unsupported multiplayer card reward room type");
    }
    let pool = card_reward_pool(player, player.character.into())?;
    let mut cards: Vec<Card> = Vec::with_capacity(count);
    for _ in 0..count {
        let roll = player.rngs.rewards.next_float(1.0) as f32;
        let rarity = roll_card_rarity(&mut player.card_rarity_offset, roll, ascension, room_type);
        let candidates: Vec<_> = pool.iter().copied().filter(|id| !cards.iter().any(|c| c.id == *id))
            .filter(|id| Card::from_factory(*id, false, 0).is_some_and(|c| c.rarity == rarity)).collect();
        let id = candidates[player.rngs.rewards.choice_index(candidates.len())];
        let upgrade_roll = player.rngs.rewards.next_float(1.0);
        // CardFactory.RollForUpgrade always consumes the roll. Rare reward
        // cards keep base chance 0; non-rares add act-index scaling (A7+ halves it).
        let scaling = if ascension >= 7 { 0.125 } else { 0.25 };
        let upgrade_odds = if rarity == CardRarity::Rare { 0.0 } else { act_index as f64 * scaling };
        let upgraded = upgrade_roll <= upgrade_odds;
        *next_id += 1;
        let mut card = Card::from_factory(id, upgraded, *next_id).ok_or("reward card factory")?;
        card.owner = owner;
        cards.push(card);
    }
    if from_combat { lasting_candy_power(player, owner, ascension, act_index, next_id, room_type, &pool, &mut cards)?; }
    apply_card_reward_modifiers(player, &mut cards, next_id, Some(if from_combat { room_type } else { RoomType::RestSite }), niche)?;
    Ok(cards)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::mp::{Character, MpRoster, PlayerSpec};

    #[test]
    fn frozen_egg_clones_and_upgrades_power_options_only_for_its_owner() {
        let mut roster=MpRoster::new("73003",&[
            PlayerSpec{net_id:100,character:Character::Ironclad},
            PlayerSpec{net_id:101,character:Character::Ironclad},
        ]).unwrap();
        let p=roster.player_mut(1).unwrap();
        let mut relic=crate::relic::Relic::new(RelicId::FrozenEgg);relic.owner=1;
        p.relics.push(relic);
        let mut power=super::super::super::card_pools::cards(crate::character::CardPool::Ironclad,true).unwrap().into_iter()
            .filter_map(|id|Card::from_factory(id,false,200)).find(|c|c.card_type==crate::tables::CardType::Power).unwrap();
        power.owner=1;
        let mut attack=Card::from_factory(crate::tables::CardId::StrikeIronclad,false,201).unwrap();
        attack.owner=1;
        let mut cards=[power,attack];
        let mut next_id=300;
        let counter=p.rngs.rewards.counter;
        apply_card_reward_modifiers(p,&mut cards,&mut next_id,Some(RoomType::RestSite),&mut crate::rng::Rng::new(1)).unwrap();
        assert!(cards[0].upgraded);
        assert_eq!((cards[0].owner,cards[0].instance_id),(1,301));
        assert!(!cards[1].upgraded);
        assert_eq!(cards[1].instance_id,201);
        assert_eq!(p.rngs.rewards.counter,counter);
        assert_eq!(roster.player(0).unwrap().relics.len(),1);
    }

    #[test]
    fn prismatic_gem_offers_every_character_pool_only_to_its_owner() {
        // PrismaticGem.ModifyCardRewardCreationOptions: the owner's combat card rewards draw
        // from UnlockState.all.CharacterCardPools; another seat keeps its own pool.
        use crate::character::CardPool;
        let mut roster=MpRoster::new("30804766658755",&[
            PlayerSpec{net_id:100,character:Character::Necrobinder},
            PlayerSpec{net_id:101,character:Character::Necrobinder},
        ]).unwrap();
        let mut gem=crate::relic::Relic::new(RelicId::PrismaticGem);gem.owner=1;
        roster.player_mut(1).unwrap().relics.push(gem);
        let own=super::super::super::card_pools::cards(CardPool::Necrobinder,true).unwrap();
        let mut next_id=1000;
        for seat in 0..2 {
            let mut foreign=0;
            for _ in 0..20 {
                let p=roster.player_mut(seat).unwrap();
                let cards=generate_card_reward(p,seat as u8,0,1,&mut next_id,3,RoomType::Monster,
                    &mut crate::rng::Rng::new(1),true).unwrap();
                foreign+=cards.iter().filter(|c|!own.contains(&c.id)).count();
            }
            assert_eq!(foreign>0,seat==1,"seat {seat}");
        }
    }

    #[test]
    fn rarity_pity_and_thresholds_use_csharp_float_arithmetic() {
        let mut offset = -0.05f32;
        for _ in 0..12 { assert_eq!(roll_card_rarity(&mut offset, 0.99, 0, RoomType::Monster), CardRarity::Common); }
        // Original-DLL action 331 records 0.06999999, not f64's 0.07.
        assert_eq!(offset, 0.06999999f32);
        // At equality C# uses '<': this is not a rare card. Double
        // accumulation would yield a 0.1 threshold and classify it Rare.
        assert_eq!(roll_card_rarity(&mut offset, 0.099999994f32, 0, RoomType::Monster), CardRarity::Uncommon);
    }

    #[test]
    fn no_gold_reward_is_distinct_from_a_positive_proportion_rounding_to_zero() {
        let specs = [PlayerSpec { net_id: 1, character: Character::Ironclad },
            PlayerSpec { net_id: 2, character: Character::Necrobinder }];
        let roster = MpRoster::new("73001", &specs).unwrap();
        let mut absent = roster.player(0).unwrap().clone();
        let mut zero = absent.clone();
        let mut absent_id = roster.next_card_id;
        let mut zero_id = absent_id;
        let absent_reward = generate(&mut absent, 0, 0, 0, &mut absent_id, 0.0, RoomType::Monster,&mut crate::rng::Rng::new(1)).unwrap();
        let zero_reward = generate(&mut zero, 0, 0, 0, &mut zero_id, 0.001, RoomType::Monster,&mut crate::rng::Rng::new(1)).unwrap();
        assert!(absent_reward.gold.is_empty());
        assert_eq!(zero_reward.gold, vec![0]);
        // GoldReward.Populate still calls NextInt(0, 1) for a zero amount.
        assert_eq!(zero.rngs.rewards.counter, absent.rngs.rewards.counter + 1);
    }

    #[test]
    fn remote_white_beast_guarantees_potion_without_updating_drop_odds() {
        let specs = [PlayerSpec { net_id: 1, character: Character::Ironclad },
            PlayerSpec { net_id: 2, character: Character::Necrobinder }];
        let roster = MpRoster::new("113", &specs).unwrap();
        let mut owner = roster.player(1).unwrap().clone();
        let mut relic = crate::relic::Relic::new(crate::tables::RelicId::WhiteBeastStatue);
        relic.owner = 1;
        owner.relics.push(relic);
        let before = owner.potion_reward_odds;
        let mut id = roster.next_card_id;
        let reward = generate(&mut owner, 1, 0, 0, &mut id, 1.0, RoomType::Monster,
            &mut crate::rng::Rng::new(1)).unwrap();
        assert!(reward.potion.is_some());
        assert_eq!(owner.potion_reward_odds, before);
    }

    #[test]
    fn reward_upgrade_roll_uses_act_index_and_scarcity_scaling() {
        let specs = [PlayerSpec { net_id: 1, character: Character::Ironclad },
            PlayerSpec { net_id: 2, character: Character::Necrobinder }];
        for ascension in [0, 10] {
            let mut saw_act_upgrade = false;
            for n in 0..512 {
                let seed = (73_001 + n).to_string();
                let roster = MpRoster::new(&seed, &specs).unwrap();
                let mut act0 = roster.player(0).unwrap().clone();
                let mut act1 = act0.clone();
                let mut id0 = roster.next_card_id;
                let mut id1 = id0;
                let reward0 = generate(&mut act0, 0, ascension, 0, &mut id0, 0.0, RoomType::Monster,&mut crate::rng::Rng::new(1)).unwrap();
                let reward1 = generate(&mut act1, 0, ascension, 1, &mut id1, 0.0, RoomType::Monster,&mut crate::rng::Rng::new(1)).unwrap();
                assert_eq!(reward0.cards.iter().map(|c| c.id).collect::<Vec<_>>(),
                    reward1.cards.iter().map(|c| c.id).collect::<Vec<_>>());
                if reward0.cards.iter().zip(&reward1.cards)
                    .any(|(a, b)| !a.upgraded && b.upgraded) {
                    saw_act_upgrade = true;
                    break;
                }
            }
            assert!(saw_act_upgrade, "act-index upgrade scaling was never observable at A{ascension}");
        }
    }

    #[test]
    fn elite_and_boss_rewards_follow_original_room_odds_and_gold() {
        // CardRarityOdds.cs: the A7 elite rare boundary is 0.05, exclusive.
        let mut offset = 0.0;
        assert_eq!(roll_card_rarity(&mut offset, 0.049, 10, RoomType::Elite), CardRarity::Rare);
        offset = 0.0;
        assert_eq!(roll_card_rarity(&mut offset, 0.05, 10, RoomType::Elite), CardRarity::Uncommon);
        assert_eq!(roll_card_rarity(&mut offset, 0.999, 10, RoomType::Boss), CardRarity::Rare);
        assert_eq!(offset, -0.05);

        let specs = [PlayerSpec { net_id: 1, character: Character::Ironclad },
            PlayerSpec { net_id: 2, character: Character::Necrobinder }];
        for ascension in [0, 10] {
            for seed in 1..=64 {
                let roster = MpRoster::new(&seed.to_string(), &specs).unwrap();
                let mut elite = roster.player(0).unwrap().clone();
                let mut rng = elite.rngs.rewards.clone();
                let drop = (rng.next_float(1.0) as f32) < 0.4f32 + 0.25f32 * 0.5f32;
                let mut next_id = roster.next_card_id;
                let reward = generate(&mut elite, 0, ascension, 0, &mut next_id, 0.0, RoomType::Elite,&mut crate::rng::Rng::new(1)).unwrap();
                assert_eq!(reward.potion.is_some(), drop);
                let range = if ascension >= 3 { 26..=33 } else { 35..=45 };
                assert_eq!(reward.gold.len(), 1);
                assert!(range.contains(&reward.gold[0]));

                let mut boss = roster.player(0).unwrap().clone();
                let reward = generate(&mut boss, 0, ascension, 0, &mut next_id, 0.0, RoomType::Boss,&mut crate::rng::Rng::new(1)).unwrap();
                assert_eq!(reward.gold, vec![if ascension >= 3 { 75 } else { 100 }]);
                assert!(reward.cards.iter().all(|card| card.rarity == CardRarity::Rare));
                assert_eq!(boss.card_rarity_offset, -0.05);
            }
        }
    }

    #[test]
    fn silken_tress_glams_first_owner_card_reward_then_disables() {
        let specs = [
            PlayerSpec { net_id: 1, character: Character::Ironclad },
            PlayerSpec { net_id: 2, character: Character::Necrobinder },
        ];
        let roster = MpRoster::new("73003", &specs).unwrap();
        let mut owner = roster.player(0).unwrap().clone();
        owner.relics.push(crate::relic::Relic::new(crate::tables::RelicId::SilkenTress));
        let mut next_id = roster.next_card_id;
        let before_id = next_id;

        let reward = generate(&mut owner, 0, 0, 0, &mut next_id, 1.0, RoomType::Monster,&mut crate::rng::Rng::new(1)).unwrap();

        assert!(reward.cards.iter().any(|card|
            card.enchantments.iter().any(|(name, amount)| *name == crate::identity::EnchantmentId::Glam && *amount == 1)));
        assert!(next_id > before_id + reward.cards.len() as u32);
        assert!(!owner.relics.iter().find(|relic| relic.id == crate::tables::RelicId::SilkenTress)
            .unwrap().enabled);
    }
}
