//! Event eligibility, room entry and live option locks.

use super::*;
use crate::run::{event_vars, events, tanx};

impl RunManager {
    pub(in crate::run) fn event_can_enchant(card: &Card, enchantment: &str) -> bool {
        if matches!(
            card.card_type,
            CardType::Status | CardType::Curse | CardType::Quest
        ) || card.is_unplayable()
        {
            return false;
        }
        // C# EnchantmentModel.CanEnchant: these enchantments are not stackable.
        if !card.enchantments.is_empty() {
            return false;
        }
        match enchantment {
            "RoyallyApproved" => matches!(card.card_type,CardType::Attack|CardType::Skill),
            "SoulsPower" => card.has_kw(KW_EXHAUST),
            "Imbued" => card.card_type == CardType::Skill,
            "Slither" => !card.x_cost,
            "Nimble" => card_info(card.id, card.upgraded).is_some_and(|info| info.gains_block),
            "Goopy" => card.has_tag(CardTag::Defend),
            // cards/enchantments.py: ATTACK_ONLY_ENCHANTMENTS
            "Sharp" | "Momentum" | "Corrupted" | "Favored" | "Vigorous" | "Instinct" => {
                card.card_type == CardType::Attack
            }
            // cards/enchantments.py:62-85
            "Spiral" => {
                card.rarity == CardRarity::Basic
                    && (card.has_tag(CardTag::Strike) || card.has_tag(CardTag::Defend))
            }
            _ => true,
        }
    }

    pub(super) fn has_event_pet(&self) -> bool {
        // C# Player.HasEventPet includes the unhatched card, Byrdine and Wuppy.
        let run = self.run_ctx();
        let relics: Vec<_> = run.owned_relics(crate::combat::PLAYER).cloned().collect();
        events::content_0113::has_event_pet(&relics, &run.deck)
    }

    /// Frozen-r7 `EventModel.is_allowed` checks used by the source-ordered event selector.
    /// This runs only at room entry, so the descriptive event IDs do not enter hot combat paths.
    pub(super) fn event_is_allowed(&self, id: crate::identity::EventId) -> bool {
        let run = self.run_ctx();
        // RunManager.EnterMapPointInternal calls CreateRoom/PullNextEvent
        // BEFORE AppendToMapPointHistory. TotalFloor is the history count;
        // our run counter has already advanced to the destination room.
        let selection_floor=run.total_floor.saturating_sub(1);
        let act = self.current_act;
        let held_potions = run.potions.iter().filter(|p| p.is_some()).count();
        let removable = self.removable_deck_indices();
        let transformable = self.transformable_deck_indices();
        let tradable_relics = run
            .owned_relics(crate::combat::PLAYER)
            .filter(|relic| Self::event_relic_is_tradable(relic))
            .count();
        let can_enchant = |name: &str| {
            run.deck
                .iter()
                .any(|card| Self::event_can_enchant(card, name))
        };

        match id {
            // events/act1.py
            EventId::BrainLeech | EventId::RoomFullOfCheese => act < 2,
            EventId::TheLegendsWereTrue => act == 0 && !run.deck.is_empty() && run.hp >= 10,
            EventId::TeaMaster => act < 2 && run.gold >= 150,

            // events/act2.py
            EventId::CrystalSphere => act > 0 && run.gold >= 100,
            EventId::DollRoom => act == 1,
            EventId::EndlessConveyor => run.gold >= 120,
            EventId::FakeMerchant => {
                act >= 1
                    && (run.gold >= 100
                        || run.potions.iter().any(|p| *p == Some(PotionId::Foulpotion)))
            }
            EventId::FieldOfManSizedHoles => can_enchant("PerfectFit"),
            // This simulator currently constructs single-player runs, so the source's
            // single-player branch is authoritative here.
            EventId::JungleMazeAdventure => true,
            EventId::LuminousChoir => {
                run.gold >= 149
                    && self
                        .relic_bags
                        .player[crate::combat::PLAYER as usize]
                        .iter()
                        .any(|bag| bag.iter().any(|id| self.player_bag_relic_allowed(*id)))
            }
            EventId::MorphicGrove => run.gold >= 100 && transformable.len() >= 2,
            EventId::PotionCourier => act > 0,
            EventId::RanwidTheElder => {
                act > 0 && run.gold >= 100 && held_potions >= 1 && tradable_relics >= 1
            }
            EventId::RelicTrader => act > 0 && tradable_relics >= 5,
            EventId::SlipperyBridge => selection_floor > 6 && !removable.is_empty(),
            EventId::SpiralingWhirlpool => can_enchant("Spiral"),
            EventId::StoneOfAllTime => act == 1 && held_potions >= 1,
            EventId::Symbiote => act > 0,
            EventId::TheFutureOfPotions => held_potions >= 2,
            EventId::WaterloggedScriptorium => run.gold >= 55,
            EventId::WelcomeToWongos => act == 1 && run.gold >= 100,
            EventId::WhisperingHollow => run.gold >= 44,

            // events/shared.py
            EventId::Amalgamator => {
                let strikes = run
                    .deck
                    .iter()
                    .filter(|card| {
                        card.rarity == CardRarity::Basic
                            && card.id != CardId::AscendersBane
                            && card.card_type != CardType::Quest
                            && !card.has_kw(KW_ETERNAL)
                            && card.has_tag(CardTag::Strike)
                    })
                    .count();
                let defends = run
                    .deck
                    .iter()
                    .filter(|card| {
                        card.rarity == CardRarity::Basic
                            && card.id != CardId::AscendersBane
                            && card.card_type != CardType::Quest
                            && !card.has_kw(KW_ETERNAL)
                            && card.has_tag(CardTag::Defend)
                    })
                    .count();
                strikes >= 2 && defends >= 2
            }
            EventId::ByrdonisNest => !self.has_event_pet(),
            // C# GraveOfTheForgotten.IsAllowed / RoundTeaParty.IsAllowed.
            EventId::GraveOfTheForgotten => self.combat.as_ref().map_or_else(
                || can_enchant("SoulsPower"),
                |c| c.players.iter().all(|player| c.player_deck(player.creature)
                    .iter().any(|card| Self::event_can_enchant(card, "SoulsPower"))),
            ),
            EventId::RoundTeaParty => run.hp >= 12 && self.combat.as_ref().is_none_or(
                |c| c.players.iter().skip(1).all(|player| c.cr(player.creature).hp >= 12),
            ),
            EventId::ColossalFlower => run.hp >= 19,
            EventId::DenseVegetation => true,
            EventId::PunchOff => selection_floor >= 6,
            EventId::TrashHeap => run.hp > 5,
            EventId::UnrestSite => run.hp * 100 <= run.max_hp * 70,
            EventId::WoodCarvings => run.deck.iter().any(|card| {
                card.rarity == CardRarity::Basic
                    && card.id != CardId::AscendersBane
                    && card.card_type != CardType::Quest
                    && !card.has_kw(KW_ETERNAL)
            }),
            EventId::ZenWeaver => run.gold >= event_vars::zen_weaver::EMOTIONAL_AWARENESS_COST,
            id if events::content_0113::owns(id) => events::content_0113::is_allowed(
                id, act as i32, self.acts[act].rooms.ancient,
                [(run.gold, run.hp, run.max_hp, self.has_event_pet())]),

            // Never selected from a random event pool.
            EventId::Neow
            | EventId::TheArchitect
            | EventId::WarHistorianRepy
            | EventId::DeprecatedEvent
            | EventId::DeprecatedAncientEvent => false,
            _ => true,
        }
    }

    pub(super) fn refresh_event_option_locks(&mut self) {
        // C# GraveOfTheForgotten/Symbiote/WoodCarvings.GenerateInitialOptions.
        let Some(event) = self.current_event.as_ref() else { return };
        if event.id == EventId::FakeMerchant {
            let gold = self.run_ctx().gold;
            let event = self.current_event.as_mut().unwrap();
            for (index, option) in event.options.iter_mut().take(6).enumerate() {
                option.enabled = event.flags & (1 << index) == 0 && gold >= event.ints[index];
            }
            return;
        }
        if event.id == EventId::SelfHelpBook {
            // C# SelfHelpBook.GenerateInitialOptions / DeckFilter: keep locked
            // options, and use NO_OPTIONS only if all three typed pools are empty.
            let enabled = [
                (CardType::Attack, "Sharp"),
                (CardType::Skill, "Nimble"),
                (CardType::Power, "Swift"),
            ].map(|(ty, enchantment)| self.run_ctx().deck.iter()
                .any(|c| c.card_type == ty && Self::event_can_enchant(c, enchantment)));
            let event = self.current_event.as_mut().unwrap();
            if enabled.iter().any(|&e| e) {
                for (option, enabled) in event.options.iter_mut().zip(enabled) {
                    option.enabled = enabled;
                }
            } else {
                event.options.clear();
                event.options.push(events::EventOption::new(
                    "skip_book", "No Options", "No valid cards"));
            }
            return;
        }
        let (option_id, enchantment) = match event.id {
            EventId::GraveOfTheForgotten => (EventOptionId::GraveOfTheForgottenInitialConfront, "SoulsPower"),
            EventId::Symbiote => (EventOptionId::SymbioteInitialApproach, "Corrupted"),
            EventId::WoodCarvings => (EventOptionId::WoodCarvingsInitialSnake, "Slither"),
            _ => return,
        };
        let enabled = self.run_ctx().deck.iter().any(|card| Self::event_can_enchant(card, enchantment));
        if let Some(option) = self.current_event.as_mut().unwrap().options.iter_mut()
            .find(|option| option.option_id.is(option_id)) {
            option.enabled = enabled;
        }
    }

    pub(super) fn enter_event_room(&mut self, ancient: bool) -> Result<(), &'static str> {
        let id = if ancient {
            let act = &mut self.acts[self.current_act];
            act.event_cursor += 1;
            act.rooms.ancient.ok_or("ancient event missing")?
        } else {
            let pool = self.acts[self.current_act].rooms.events.clone();
            if pool.is_empty() {
                return Err("event pool empty");
            }
            let start = self.acts[self.current_act].event_cursor;
            let mut index = start;
            let mut selected = None;
            for _ in 0..pool.len() {
                let candidate = pool[index % pool.len()];
                if candidate == EventId::LuminousChoir && self.run_ctx().gold >= 149 {
                    // HasAvailableRelics calls GetAvailableDeque, which prunes
                    // disallowed relics. Player.CreateForNewRun uses new
                    // RelicGrabBag(): refresh=false; solo has no MP fallback.
                    self.prune_player_relic_bag();
                }
                if !self.visited_event_ids.iter().any(|&seen| seen == candidate) && self.event_is_allowed(candidate)
                {
                    selected = Some(candidate);
                    break;
                }
                index += 1;
            }
            let candidate = selected.unwrap_or(pool[index % pool.len()]);
            self.acts[self.current_act].event_cursor = index + 1;
            // ActModel.PullNextEvent: LanternKey.ModifyNextEvent replaces the
            // validated draw in Glory; only the replacement is marked visited.
            if self.current_act == 2 && self.run_ctx().deck.iter().any(|card| card.id == CardId::LanternKey) {
                EventId::WarHistorianRepy
            } else {
                candidate
            }
        };

        if !self.visited_event_ids.contains(&id) {
            self.visited_event_ids.push(id);
        }
        let run_seed = self.run_ctx().rngs.seed;
        let (gold, hp, max_hp, has_regal_pillow) = {
            let run = self.run_ctx();
            (
                run.gold,
                run.hp,
                run.max_hp,
                run.has_owned_relic(crate::combat::PLAYER, RelicId::RegalPillow),
            )
        };
        let rest_heal = max_hp * 3 / 10 + if has_regal_pillow { 15 } else { 0 };
        self.current_event =
            events::initialize(id, run_seed, gold, rest_heal, hp, max_hp).or_else(|| {
                Some(EventState::new(
                    id,
                    Rng::new(run_seed.wrapping_add(deterministic_hash64(id.name()))),
                ))
            });
        // EventModel.BeginEvent (0.114.0) finishes the event after an initialization fault and rethrows.
        self.initialize_event_options(id).inspect_err(|_| self.finish_faulted_event())
    }

    fn initialize_event_options(&mut self, id: EventId) -> Result<(), &'static str> {
        if id == EventId::WelcomeToWongos {
            self.initialize_wongo()?;
        } else if id == EventId::FakeMerchant {
            self.initialize_fake_merchant()?;
        } else if id == EventId::RanwidTheElder {
            self.initialize_ranwid()?;
        } else if id == EventId::RelicTrader {
            self.initialize_relic_trader()?;
        } else if id == EventId::Vakuu {
            self.heal_before_ancient_event()?;
        } else if id == EventId::Nonupeipe {
            self.initialize_nonupeipe()?;
        } else if id == EventId::StoneOfAllTime {
            self.initialize_stone_of_all_time()?;
        } else if id == EventId::Orobas {
            self.initialize_orobas()?;
        } else if id == EventId::Tezcatara {
            self.initialize_tezcatara()?;
        } else if id == EventId::Darv {
            self.initialize_darv()?;
        } else if id == EventId::Pael {
            self.initialize_pael()?;
        } else if id==EventId::Tanx {
            self.heal_before_ancient_event()?;
            let deck=self.run_ctx().deck.clone();
            tanx::options(self.current_event.as_mut().unwrap(),&deck);
        } else if id == EventId::TheFutureOfPotions {
            self.initialize_future_potions()?;
        } else if id == EventId::ColorfulPhilosophers {
            self.initialize_colorful_philosophers()?;
        }
        if id == EventId::EndlessConveyor {
            self.resume_conveyor();
        }
        if id == EventId::PunchOff {
            self.prepare_punch_off()?;
        }
        if id==EventId::TheLanternKey {
            self.prepare_event_combat(EncounterId::MysteriousKnightEventEncounter)?;
        }
        if id == EventId::SlipperyBridge {
            let mut event = self.current_event.take().unwrap();
            self.roll_bridge_card(&mut event)?;
            self.current_event = Some(event);
        }
        self.refresh_event_option_locks();
        self.phase = RunPhase::Event;
        if self
            .current_event
            .as_ref()
            .is_some_and(|event| !event.options.is_empty())
        {
            self.unported = None;
        } else {
            self.unported = Some(events::unported_reason(id));
        }
        Ok(())
    }
}
