//! Ordered event effects, death prevention, relic pickups and continuation pages.

use super::*;
use crate::run::events;

impl RunManager {
    pub(super) fn obtain_event_relic(&mut self, id: RelicId) -> Result<(), &'static str> {
        self.remove_relic_from_bags(id)?;
        if self.run_ctx().total_floor == 1 && neow_rewards::NEOW_RELICS.contains(&id) {
            let mut relic = Relic::new(id);
            relic.floor_added_to_deck = self.run_ctx().total_floor;
            self.run_ctx_mut().relics.push(relic);
            return self.apply_neow_pickup(id);
        }
        match id {
            RelicId::FakeLeesWaffle | RelicId::FakeMango => {
                shop::attach_relic(self.run_ctx_mut(),id);
                if id == RelicId::FakeLeesWaffle {
                    self.apply_event_effect(EventEffect::Heal(self.run_ctx().max_hp / 10))?;
                } else {
                    self.apply_event_effect(EventEffect::GainMaxHp(3))?;
                }
            }
            // C# BigMushroom.AfterObtained / FragrantMushroom.AfterObtained.
            RelicId::BigMushroom | RelicId::FragrantMushroom => {
                shop::attach_relic(self.run_ctx_mut(),id);
                if id == RelicId::BigMushroom {
                    self.apply_event_effect(EventEffect::GainMaxHp(20))?;
                } else {
                    // FragrantMushroom.AfterObtained upgrades even after fatal Damage.
                    self.apply_event_effect(EventEffect::LoseHp(15))?;
                    self.apply_event_effect(EventEffect::UpgradeRandomDeckCards(2))?;
                }
            }
            _ => {
                let pickup = shop::add_relic(self.run_ctx_mut(), id);
                if self.offer_nr_pickup(id)? { return Ok(()); }
                if let Err(reason) = pickup {
                    self.unported = Some(reason);
                }
            }
        }
        Ok(())
    }

    pub(super) fn apply_event_effect(&mut self, effect: EventEffect) -> Result<(), &'static str> {
        match effect {
            EventEffect::LoseHp(amount) => {
                // C# CreatureCmd.Damage -> Kill -> Hook.ShouldDie also runs
                // outside combat. LizardTail.ShouldDieLate / FairyInABottle.
                // ShouldDie can prevent death; do not approximate those hooks
                // with raw HP loss and then enter the terminal-death guards.
                let multiplayer = self.is_multiplayer();
                if let Err(reason) = slippery_bridge::damage_event_player(self.run_ctx_mut(), amount, multiplayer) {
                    self.unported = Some(reason);
                    return Err(reason);
                }
                if self.run_ctx().hp == 0 {
                    self.phase = RunPhase::RunOver;
                }
            }
            EventEffect::Heal(amount) => {
                let run = self.run_ctx_mut();
                run.hp = (run.hp + amount.max(0)).min(run.max_hp);
            }
            EventEffect::GainMaxHp(amount) => {
                let run = self.run_ctx_mut();
                let amount = amount.max(0);
                run.max_hp += amount;
                run.hp += amount;
            }
            EventEffect::LoseMaxHp(amount) => {
                let run = self.run_ctx_mut();
                run.max_hp = (run.max_hp - amount.max(0)).max(1);
                run.hp = run.hp.min(run.max_hp);
            }
            EventEffect::GainGold(amount) => { treasure::gain_gold(self.run_ctx_mut(), amount); }
            EventEffect::LoseGold(amount) => {
                let run = self.run_ctx_mut();
                run.gold = (run.gold - amount.max(0)).max(0);
            }
            EventEffect::AddCard(id) => self.add_card_to_deck(id)?,
            EventEffect::AddRelic(id) => self.obtain_event_relic(id)?,
            EventEffect::RollTrashRelic => return Err("event RNG required"),
            EventEffect::UpgradeRandomDeckCards(count) => {
                // FragrantMushroom.AfterObtained: owner NonCombatGeneration (0.113.0).
                let mut rng = self.run_ctx().rngs.non_combat_generation.clone();
                self.upgrade_random_event_cards(&mut rng, count);
                self.run_ctx_mut().rngs.non_combat_generation = rng;
            }
        }
        Ok(())
    }

    pub(super) fn upgrade_random_event_cards(&mut self, rng: &mut Rng, count: usize) {
        let len = self.run_ctx().deck.len();
        let mut candidates = Vec::new();
        for index in 0..len {
            if self.run_ctx_mut().is_deck_card_upgradable(index) {
                candidates.push(index as crate::card::KRef);
            }
        }
        // C# ListExtensions.StableShuffle sorts with .NET's unstable IntroSort.
        crate::flow::dotnet_sort_cards(&mut candidates, &self.run_ctx().deck);
        rng.shuffle(&mut candidates);
        for index in candidates.into_iter().take(count) {
            self.run_ctx_mut().upgrade_deck_card(index as usize);
        }
    }

    pub(super) fn apply_event_resolution(&mut self, mut event: EventState, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        let resolution =
            events::choose(&mut event, option_id).ok_or("event option unported")?;
        for effect in resolution.effects {
            // A fatal CreatureCmd.Damage does not abort the option: CreatureCmd.Kill
            // (CreatureCmd.cs:541-573) only ends the run, and DenseVegetation, ThisOrThat and
            // TrashHeap still grant their gold or relic.
            if self.unported.is_some() {
                break;
            }
            if effect == EventEffect::RollTrashRelic {
                let id = events::roll_trash_relic(&mut event);
                self.obtain_event_relic(id)?;
                continue;
            }
            self.apply_event_effect(effect)?;
        }
        if self.run_ctx().hp <= 0 {
            self.current_event = None;
            self.phase = RunPhase::RunOver;
            self.unported = None;
            return Ok(());
        }
        if self.unported.is_some() {
            self.current_event = Some(event);
            return Ok(());
        }
        if resolution.finished {
            self.current_event = None;
            self.phase = RunPhase::MapChoice;
            self.unported = None;
        } else {
            event.refresh_public_page(self.run_ctx().hp);
            event.options.replace(resolution.next_options);
            self.current_event = Some(event);
        }
        Ok(())
    }

    /// EventModel.FinishAfterFault (0.114.0): the event ends without options. The caller
    /// still returns the fault, and a fail-closed `unported` marker stays set.
    pub(in crate::run::manager) fn finish_faulted_event(&mut self) {
        self.current_event = None;
        if self.phase == RunPhase::Event {
            if let Some(combat) = self.combat.take() {
                self.run = Some(combat.run);
            }
        }
        self.pending_run_choice = None;
        self.phase = if self.run_ctx().hp <= 0 { RunPhase::RunOver } else { RunPhase::MapChoice };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn architect_at_proceed() -> RunManager {
        let mut run = RunManager::new(42, RunOptions::default());
        let mut event = EventState::new(EventId::TheArchitect, Rng::new(1));
        event.ints[0] = 1;
        event.options.push(EventOption::new("proceed", "Continue", ""));
        run.current_event = Some(event);
        run.phase = RunPhase::Event;
        run
    }

    #[test]
    fn faulted_option_finishes_the_event_and_surfaces_the_fault() {
        let mut run = architect_at_proceed();
        run.unported = Some("fail-closed marker");
        assert_eq!(run.take_event_choice("proceed"), Err("Architect requires final boss victory"));
        assert!(run.current_event.is_none());
        assert_eq!(run.phase, RunPhase::MapChoice);
        assert!(!run.available_actions().iter().any(|a| a.kind == RunActionKind::EventChoice));
        assert_eq!(run.unported, Some("fail-closed marker"));
    }

    #[test]
    fn rejected_option_leaves_the_event_open() {
        let mut run = architect_at_proceed();
        assert_eq!(run.take_event_choice("advance"), Err("invalid Architect option"));
        assert_eq!(run.phase, RunPhase::Event);
        assert!(run.current_event.is_some());
    }

    #[test]
    fn faulted_option_selection_finishes_the_event_and_surfaces_the_fault() {
        let mut run = RunManager::new(42, RunOptions::default());
        run.current_event = events::initialize(EventId::DrowningBeacon, 42, 0, 0, 80, 80);
        run.run_ctx_mut().room_type = RoomType::Event;
        run.unported = Some("fail-closed marker");
        let card = run.run_ctx().deck[0].clone();
        run.pending_run_choice = Some(RunCardChoice {
            wire_source: Some("test:event_fault"), prompt: "Choose a card",
            options: vec![RunChoiceCard { instance_id: card.instance_id, card_id: card.id, source_pile: "deck" }],
            selected: Vec::new(), free_slots: Vec::new(), min_choices: 1, max_choices: 1,
            allow_skip: false, single_select: true, effect: RunChoiceEffect::AddCards,
            resume: ChoiceResume::Event, reward_cards: Vec::new(),
        });
        run.phase = RunPhase::CardReward;
        assert_eq!(run.resolve_run_choice(0), Err("invalid reward card selection"));
        assert!(run.current_event.is_none());
        assert!(run.pending_run_choice.is_none());
        assert_eq!(run.phase, RunPhase::MapChoice);
        assert_eq!(run.unported, Some("fail-closed marker"));
    }
}
