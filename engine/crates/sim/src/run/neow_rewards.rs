//! C# Kaleidoscope.AfterObtained, NeowsBones.AfterObtained / Neow.AllPossibleOptions.
use crate::character::CardPool;
use super::*;

pub(super) const NEOW_RELICS: &[RelicId] = &[
    RelicId::CursedPearl, RelicId::DowsingRod, RelicId::HeftyTablet,
    RelicId::LargeCapsule, RelicId::LeafyPoultice, RelicId::NeowsBones,
    RelicId::NeowsSacrifice, RelicId::PrecariousShears, RelicId::SilkenTress,
    RelicId::SilverCrucible, RelicId::ArcaneScroll, RelicId::BoomingConch,
    RelicId::FishingRod, RelicId::GoldenPearl, RelicId::Kaleidoscope,
    RelicId::LeadPaperweight, RelicId::LostCoffer, RelicId::MassiveScroll,
    RelicId::NeowsTorment, RelicId::NewLeaf, RelicId::PhialHolster,
    RelicId::PreciseScissors, RelicId::ScrollBoxes, RelicId::WingedBoots,
    RelicId::LavaRock, RelicId::NeowsTalisman, RelicId::NutritiousOyster,
    RelicId::Pomander, RelicId::SmallCapsule, RelicId::StoneHumidifier,
];

impl RunManager {
    pub(super) fn choose_event_0113(&mut self, mut event: EventState,
        option: EventOptionIdentity) -> Result<(), &'static str> {
        use crate::run::events::content_0113::{self, Outcome};
        match content_0113::choose(&mut event, option, self.run_ctx().gold)? {
            Outcome::Continue => { self.current_event = Some(event); return Ok(()); }
            Outcome::Effects(effects) => for effect in effects { self.apply_event_effect(effect)?; },
            Outcome::WaterfallRelic => {
                let rarity = crate::run::events::relic_rarity(&mut event.rng);
                let relic = self.pull_player_relic(Some(rarity), false);
                self.obtain_event_relic(relic)?;
                for _ in 0..crate::run::event_vars::waterfall_of_obvious_secrets::BEAT_UP_CURSE_COUNT {
                    self.add_card_to_deck(CardId::Guilty)?;
                }
            }
            Outcome::WaterfallRare => {
                self.apply_event_effect(EventEffect::LoseGold(crate::run::event_vars::waterfall_of_obvious_secrets::NEGOTIATE_COST))?;
                self.add_negotiated_rare_card()?;
            }
            Outcome::MuseumTake(relic) => {
                self.obtain_event_relic(relic)?;
                let pool = super::super::card_pools::cards(CardPool::Curse, self.is_multiplayer())?;
                let curse = content_0113::museum_curse(
                    pool,
                    &mut self.run_ctx_mut().rngs.non_combat_generation,
                )?;
                self.add_card_to_deck(curse)?;
            }
            Outcome::Wuppy(max_hp) => {
                if max_hp == 60 { self.add_card_to_deck(CardId::Injury)?; }
                else {
                    let loss = content_0113::wuppy_hp_loss(self.run_ctx().hp);
                    self.apply_event_effect(EventEffect::LoseHp(loss))?;
                }
                let index = shop::attach_relic(self.run_ctx_mut(), RelicId::Wuppy);
                let relic = &mut self.run_ctx_mut().relics[index];
                relic.counter = max_hp;
                relic.counter2 = max_hp;
                relic.flag2 = true;
            }
            Outcome::Potion => {
                let pool = super::super::potion_pools::cards(self.character).ok_or("Wuppy potion pool missing")?;
                let index = self.run_ctx_mut().rngs.rewards.choice_index(pool.len());
                self.reward = RewardState::default();
                self.reward.items.push(RewardItem {
                    kind: RewardItemKind::Potion(pool[index]), consumed: false, skippable: true,
                    skip_completes: true, add_injury_after: false, neows_bones_final: false,
                });
                self.current_event = None;
                self.advance_rewards();
                return Ok(());
            }
        }
        self.current_event = None;
        self.phase = RunPhase::MapChoice;
        self.unported = None;
        Ok(())
    }

    pub(super) fn offer_kaleidoscope(&mut self) -> Result<(), &'static str> {
        let mut reward = RewardState::default();
        for _ in 0..2 {
            let mut pools: Vec<_> = [
                crate::character::Character::Defect,
                crate::character::Character::Fool,
                crate::character::Character::Ironclad,
                crate::character::Character::Necrobinder,
                crate::character::Character::Regent,
                crate::character::Character::Silent,
            ].into_iter().filter(|&pool| pool != self.character).collect();
            self.run_ctx_mut().rngs.non_combat_generation.shuffle(&mut pools);
            let mut cards = ArrayVec::new();
            for pool in pools.into_iter().take(3) {
                let rarity = self.roll_base_card_rarity();
                #[cfg(feature="selector-proof")]
                if self.options.int1_training_reward_pools {
                    let ids=crate::cardgen::character_pool(pool.into(),false,None,Some(rarity))
                        .ok_or("int1 Kaleidoscope combat pool missing")?.to_vec();
                    cards.push(self.generate_card_from_pool(&ids,rarity,&[],true)?);
                    continue;
                }
                cards.push(self.generate_noncombat_card(pool.into(),rarity,&[],true)?);
            }
            self.apply_card_reward_relic_hooks(&mut cards, false);
            reward.items.push(RewardItem {
                kind: RewardItemKind::Card { cards, closed: false,
                    // Kaleidoscope uses the preset-cards CardReward constructor,
                    // which never subscribes to Player.RelicObtained.
                    reroll: Some(CardRewardRerollOptions::EmptyPool),
                    progress: CardRewardProgress { ignores_obtained_relics: true, ..Default::default() } },
                consumed: false, skippable: true, skip_completes: false,
                add_injury_after: false, neows_bones_final: false,
            });
        }
        self.reward = reward;
        self.advance_rewards();
        Ok(())
    }

    pub(super) fn offer_neows_bones(&mut self) -> Result<(), &'static str> {
        // Fully unlocked solo Neow profile. MassiveScroll.IsAllowed requires MP;
        // other initial-floor IsAllowed/IsAllowedAtNeow predicates are satisfied.
        if self.is_multiplayer() {
            return Err("NeowsBones multiplayer run ownership is unported");
        }
        let mut relics: Vec<_> = NEOW_RELICS.iter().copied()
            .filter(|id| !matches!(id, RelicId::NeowsBones | RelicId::MassiveScroll))
            .collect();
        self.run_ctx_mut().rngs.non_combat_generation.shuffle(&mut relics);
        self.reward = RewardState::default();
        for (index, id) in relics.into_iter().take(2).enumerate() {
            self.reward.items.push(RewardItem {
                kind: RewardItemKind::Relic(id), consumed: false, skippable: false,
                skip_completes: true, add_injury_after: false, neows_bones_final: index == 1,
            });
        }
        self.advance_rewards();
        Ok(())
    }

    pub(super) fn add_neows_bones_curse(&mut self) -> Result<(), &'static str> {
        let mut curses: Vec<_> = super::super::card_pools::cards(CardPool::Curse, self.is_multiplayer())?
            .into_iter().filter(|&id| card_info(id, false).is_some_and(|c| c.gen_modifiers))
            .collect();
        curses.sort_by_key(|id| id.name());
        if curses.is_empty() { return Err("NeowsBones curse pool empty"); }
        let index = self.run_ctx_mut().rngs.non_combat_generation.choice_index(curses.len());
        self.add_card_to_deck(curses[index])
    }
}


#[cfg(test)]
mod tests {
    use super::*;


    #[test]
    fn solo_museum_take_and_neows_bones_use_owner_non_combat_generation() {
        use crate::identity::{EventId, EventOptionId as O, EventPageId as P};
        let mut mgr = RunManager::new(4100000, RunOptions::default());
        mgr.unported = None;
        let before = mgr.run_ctx().rngs.clone();
        let mut event = EventState::new(EventId::MuseumOfTorture, Rng::new(7));
        crate::run::events::content_0113::initialize(&mut event).unwrap();
        let offered = event.relics[0];
        mgr.current_event = Some(event);
        mgr.phase = RunPhase::Event;
        mgr.take_event_choice("enter_museum").unwrap();
        assert_eq!(mgr.current_event.as_ref().unwrap().options.page.id, P::MuseumOfTortureLocked);
        mgr.take_event_choice("view_display").unwrap();
        assert_eq!(mgr.current_event.as_ref().unwrap().options.page.id, P::MuseumOfTortureDisplay);
        mgr.take_event_choice("take").unwrap();
        assert_eq!(mgr.run_ctx().relics.last().unwrap().id, offered);
        assert_eq!(mgr.run_ctx().deck.last().unwrap().card_type, CardType::Curse);
        assert_eq!(mgr.run_ctx().rngs.non_combat_generation.counter, before.non_combat_generation.counter + 1);
        assert_eq!(mgr.run_ctx().rngs.niche, before.niche);
        assert_eq!(mgr.run_ctx().rngs.rewards, before.rewards);

        let mut bones = RunManager::new(4100000, RunOptions::default());
        let before = bones.run_ctx().rngs.clone();
        bones.offer_neows_bones().unwrap();
        assert_eq!(bones.run_ctx().rngs.non_combat_generation.counter, before.non_combat_generation.counter + 1);
        assert_eq!(bones.run_ctx().rngs.rewards, before.rewards);
        bones.add_neows_bones_curse().unwrap();
        assert_eq!(bones.run_ctx().rngs.non_combat_generation.counter, before.non_combat_generation.counter + 2);
        assert_eq!(bones.run_ctx().rngs.niche, before.niche);
    }
}
