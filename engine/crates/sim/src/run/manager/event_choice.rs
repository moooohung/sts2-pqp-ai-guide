//! Solo event option validation and dispatch. All parameterized offers keep their retained identity.

mod ancients;
mod crystal_sphere;
mod glory;
mod hive;
mod overgrowth;
mod shared;
mod trades;
mod underdocks;

use super::*;
use crate::run::events;

impl RunManager {
    pub(super) fn take_event_choice<S: EventOptionSelector>(&mut self, option_id: S) -> Result<(), &'static str> {
        if self.phase != RunPhase::Event {
            return Err("not in event");
        }
        let option_id = {
            let event = self.current_event.as_ref().ok_or("event is unported")?;
            option_id.resolve(event)
        };
        let event = self.current_event.as_ref().unwrap();
        if event.id == EventId::TheArchitect {
            if !option_id.is(Self::architect_option(event)) { return Err("invalid Architect option"); }
        } else if !event.options.iter().any(|option| option.option_id == option_id && option.enabled) {
            return Err("invalid event option");
        }
        // EventSynchronizer.ChooseOrFinish (0.114.0): a fault inside a valid option
        // finishes the event, keeps the mutations made before it, and rethrows.
        self.resolve_event_choice(option_id).inspect_err(|_| self.finish_faulted_event())
    }

    fn resolve_event_choice(&mut self, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        match self.current_event.as_ref().unwrap().id {
            EventId::TheArchitect => return self.choose_architect(),
            EventId::TheFutureOfPotions => return self.trade_future_potion(option_id),
            _ => {}
        }
        self.replay_event=self.current_event.clone();
        let event = self.current_event.take().unwrap();

        use EventId as E;
        use EventOptionId as O;
        match (event.id, option_id.id) {
            (id, _) if events::content_0113::owns(id) => self.choose_event_0113(event, option_id),
            (E::Orobas, _) => self.choose_orobas(event, option_id),
            (E::TinkerTime, _) => self.choose_tinker_time(event, option_id),
            (E::Trial, _) => self.choose_trial(event, option_id),
            (E::Reflections, _) => self.choose_reflections(event, option_id),
            (E::BattlewornDummy, _) => self.choose_battleworn_dummy(event, option_id),
            (E::StoneOfAllTime, _) => self.choose_stone_of_all_time(event, option_id),
            (E::Tezcatara, _) => self.choose_tezcatara(event, option_id),
            (E::RelicTrader, _) => self.choose_relic_trader(event, option_id),
            (E::FakeMerchant, _) => self.choose_fake_merchant(event, option_id),
            (E::WelcomeToWongos, _) => self.choose_welcome_to_wongos(event, option_id),
            (E::RanwidTheElder, _) => self.choose_ranwid_the_elder(event, option_id),
            (E::Tanx, _) => self.choose_tanx(event, option_id),
            (E::Nonupeipe, _) => self.choose_nonupeipe(event, option_id),
            (E::Vakuu, _) => self.choose_vakuu(event, option_id),
            (E::Darv, _) => self.choose_darv(event, option_id),
            (E::RoundTeaParty, _) => self.choose_round_tea_party(event, option_id),
            (E::EndlessConveyor, _) => self.choose_conveyor(event, option_id),
            (E::SlipperyBridge, _) => self.choose_bridge(event, option_id),
            (E::PunchOff, _) => self.choose_punch_off(event, option_id),
            (E::CrystalSphere, _) => self.choose_crystal_sphere(event, option_id),
            (E::DollRoom, _) => self.choose_doll_room(event, option_id),
            (E::FieldOfManSizedHoles, _) => self.choose_field_of_man_sized_holes(option_id),
            (E::InfestedAutomaton, _) => self.choose_infested_automaton(option_id),
            (E::SpiritGrafter, _) => self.choose_spirit_grafter(option_id),
            (E::ColorfulPhilosophers, _) => self.choose_colorful_philosophers(event, option_id),
            (E::WarHistorianRepy, _) => self.choose_war_historian_repy(event, option_id),
            (E::TheLanternKey, _) => self.choose_the_lantern_key(event, option_id),
            (E::WhisperingHollow, _) => self.choose_whispering_hollow(event, option_id),
            (E::JungleMazeAdventure, _) => self.choose_jungle_maze_adventure(event, option_id),
            (E::Pael, _) => self.choose_pael(event, option_id),
            (E::SapphireSeed, _) => self.choose_sapphire_seed(option_id),
            (E::TabletOfTruth, _) => self.choose_tablet_of_truth(event, option_id),
            (E::SelfHelpBook, _) => self.choose_self_help_book(option_id),
            (E::BrainLeech, _) => self.choose_brain_leech(option_id),
            (E::LuminousChoir, _) => self.choose_luminous_choir(event, option_id),
            (E::RoomFullOfCheese, _) => self.choose_room_full_of_cheese(option_id),
            (E::ThisOrThat, O::ThisOrThatInitialOrnate) => self.choose_this_or_that(event),
            (E::Amalgamator, O::AmalgamatorInitialCombineStrikes | O::AmalgamatorInitialCombineDefends) => {
                self.choose_amalgamator(option_id)
            }
            (E::AromaOfChaos, _) => self.choose_aroma_of_chaos(event, option_id),
            (E::DoorsOfLightAndDark, O::DoorsOfLightAndDarkInitialLight) => self.choose_doors_light(),
            (E::DoorsOfLightAndDark, O::DoorsOfLightAndDarkInitialDark) => self.choose_doors_dark(),
            (E::DrowningBeacon, O::DrowningBeaconInitialBottle) => self.bottle_drowning_beacon(),
            (E::GraveOfTheForgotten, O::GraveOfTheForgottenInitialConfront) => self.choose_grave_of_the_forgotten(),
            (E::MorphicGrove, O::MorphicGroveInitialGroup) => self.choose_morphic_grove(event),
            (E::PotionCourier, _) => self.choose_potion_courier(option_id),
            (E::SpiralingWhirlpool, O::SpiralingWhirlpoolInitialObserve) => self.choose_spiraling_whirlpool(),
            (E::Symbiote, _) => self.choose_symbiote(event, option_id),
            (E::WoodCarvings, _) => self.choose_wood_carvings(option_id),
            (E::ZenWeaver, O::ZenWeaverInitialEmotionalAwareness | O::ZenWeaverInitialArachnidAcupuncture) => {
                self.choose_zen_weaver(option_id)
            }
            (E::WaterloggedScriptorium, O::WaterloggedScriptoriumInitialTentacleQuill | O::WaterloggedScriptoriumInitialPricklySponge) => {
                self.choose_waterlogged_scriptorium(option_id)
            }
            (E::DenseVegetation, O::DenseVegetationRestFight) => self.fight_dense_vegetation(),
            (E::Wellspring, O::WellspringInitialBathe) => self.bathe_at_wellspring(),
            (E::Wellspring, O::WellspringInitialBottle) => self.bottle_wellspring(),
            (E::TheLegendsWereTrue, O::TheLegendsWereTrueInitialSlowlyFindAnExit) => {
                self.choose_the_legends_were_true(event, option_id)
            }
            (E::UnrestSite, O::UnrestSiteInitialKill) => self.choose_unrest_site(event, option_id),
            _ => self.apply_event_resolution(event, option_id),
        }
    }

    fn architect_option(event: &EventState) -> EventOptionId {
        if event.ints[0] > 1 {
            EventOptionId::TheArchitectDialogueCurrentLineIndex
        } else {
            EventOptionId::TheArchitectProceed
        }
    }

    fn choose_architect(&mut self) -> Result<(), &'static str> {
        let final_boss_defeated = self.observation_final_boss_defeated();
        let event = self.current_event.as_mut().unwrap();
        if Self::architect_option(event) == EventOptionId::TheArchitectProceed {
            if !final_boss_defeated { return Err("Architect requires final boss victory"); }
            self.current_event = None;
            self.full_run_victory = true;
            self.phase = RunPhase::RunOver;
        } else {
            event.ints[0] -= 1;
            if let events::native_identity::EventParameter::Counter(line) = event.options.page.parameter {
                event.options.page.parameter = events::native_identity::EventParameter::Counter(line + 1);
            }
            event.options.clear();
            event.options.push(EventOption::new(
                if event.ints[0] > 1 { "advance" } else { "proceed" }, "Continue", ""));
        }
        Ok(())
    }
}
