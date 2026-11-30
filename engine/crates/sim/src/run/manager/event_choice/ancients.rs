use super::*;
use crate::run::card_pools;

impl RunManager {
    pub(in crate::run::manager) fn initialize_nonupeipe(&mut self) -> Result<(), &'static str> {
        self.heal_before_ancient_event()?;
        let allowed=self.observation_nonupeipe_bracelet_allowed();
        Self::populate_nonupeipe_options(self.current_event.as_mut().ok_or("Nonupeipe event missing")?,allowed);
        Ok(())
    }

    pub(in crate::run) fn populate_nonupeipe_options(event:&mut EventState,bracelet_allowed:bool){
        // Nonupeipe.OptionPool insertion order, followed by the conditional
        // tenth option. Take(3) occurs only AFTER shuffling the entire list.
        let mut pool=vec![
            (RelicId::BlessedAntler,"Blessed Antler"),(RelicId::BrilliantScarf,"Brilliant Scarf"),
            (RelicId::DelicateFrond,"Delicate Frond"),(RelicId::DiamondDiadem,"Diamond Diadem"),
            (RelicId::FurCoat,"Fur Coat"),(RelicId::Glitter,"Glitter"),
            (RelicId::JewelryBox,"Jewelry Box"),(RelicId::LoomingFruit,"Looming Fruit"),
            (RelicId::SignetRing,"Signet Ring")];
        if bracelet_allowed {
            pool.push((RelicId::BeautifulBracelet,"Beautiful Bracelet"));
        }
        event.rng.shuffle(&mut pool);
        for ((id,label),option) in pool.into_iter().take(3).zip(["relic_1","relic_2","relic_3"]) {
            event.relics.push(id);
            event.options.push(EventOption::new(option,label,"Gain an ancient relic"));
        }
    }

    pub(super) fn choose_tanx(&mut self, event: EventState, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        let index=event.options.iter().position(|o|o.option_id==option_id).ok_or("Tanx option missing")?;
        let id=event.relics[index];
        self.remove_relic_from_bags(id)?;
        shop::attach_relic(self.run_ctx_mut(),id);
        self.phase=RunPhase::MapChoice;self.unported=None;
        match id {
            RelicId::TanxsWhistle=>self.add_card_to_deck(CardId::Whistle)?,
            RelicId::Claws=>{
                let candidates=self.transformable_deck_indices();
                let max=candidates.len().min(6);
                if max>0 {self.begin_run_card_choice("relic:CLAWS","Choose up to 6 cards to transform",
                    &candidates,0,max,true,RunChoiceEffect::TransformMaul,ChoiceResume::MapChoice);}
            }
            RelicId::TriBoomerang=>{
                let candidates:Vec<_>=self.run_ctx().deck.iter().enumerate().filter_map(|(i,c)|
                    Self::event_can_enchant(c,"Instinct").then_some(i)).collect();
                let count=candidates.len().min(3);
                if count>0 {self.begin_run_card_choice("relic:TRI_BOOMERANG","Choose cards for Instinct",
                    &candidates,count,count,false,RunChoiceEffect::Enchant{name:crate::identity::EnchantmentId::Instinct,amount:1},ChoiceResume::MapChoice);}
            }
            _=>{}
        }
        Ok(())
    }

    pub(super) fn choose_nonupeipe(&mut self, event: EventState, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        let index=event.options.iter().position(|o|o.option_id==option_id)
            .ok_or("Nonupeipe option missing")?;
        let id=*event.relics.get(index).ok_or("Nonupeipe relic missing")?;
        self.remove_relic_from_bags(id)?;
        let mut relic=Relic::new(id);
        relic.floor_added_to_deck=self.run_ctx().total_floor;
        if id==RelicId::FurCoat{
            let coords=self.acts[self.current_act].map.as_ref().unwrap()
                .fur_coat_coords(self.run_ctx().rngs.seed,0,&self.run_ctx().relics);
            relic.counter=self.current_act as i32;
            relic.set_fur_coat_coords(&coords).map_err(|_|"Fur Coat coordinate capacity")?;
        }
        self.run_ctx_mut().relics.push(relic);
        self.phase=RunPhase::MapChoice;
        self.unported=None;
        match id {
            RelicId::JewelryBox=>self.add_card_to_deck(CardId::Apotheosis)?,
            RelicId::LoomingFruit=>self.apply_event_effect(EventEffect::GainMaxHp(31))?,
            RelicId::SignetRing=>self.apply_event_effect(EventEffect::GainGold(888))?,
            RelicId::BeautifulBracelet=>{
                // BeautifulBracelet.cs:34 TakeRandom on owner NonCombatGeneration,
                // then Take(4); no player selector or extra random choices.
                let mut cards:Vec<_>=self.run_ctx().deck.iter().enumerate()
                    .filter_map(|(i,c)|Self::event_can_enchant(c,"Swift").then_some(i)).collect();
                self.run_ctx_mut().rngs.non_combat_generation.shuffle(&mut cards);
                for index in cards.into_iter().take(4) {
                    if !crate::card::enchant::apply_static_enchantment(
                        &mut self.run_ctx_mut().deck[index],"Swift",2) {
                        return Err("Nonupeipe BeautifulBracelet Swift capacity");
                    }
                }
            }
            _=>{}
        }
        Ok(())
    }

    pub(super) fn choose_vakuu(&mut self, event: EventState, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        let index = event.options.iter().position(|o| o.option_id == option_id)
            .ok_or("Vakuu option missing")?;
        let id = *event.relics.get(index).ok_or("Vakuu relic missing")?;
        self.remove_relic_from_bags(id)?;
        shop::attach_relic(self.run_ctx_mut(),id);
        self.phase = RunPhase::MapChoice;
        self.unported = None;
        match id {
            RelicId::BloodSoakedRose => self.add_card_to_deck(CardId::Enthralled)?,
            RelicId::SereTalon => {
                // CreatureCmd.LoseMaxHp damages before SetMaxHp; lethal
                // loss must go through the same death-prevention hooks.
                let new_max = self.run_ctx().max_hp - 9;
                let damage = self.run_ctx().hp - new_max;
                if damage > 0 { self.apply_event_effect(EventEffect::LoseHp(damage))?; }
                let run = self.run_ctx_mut();
                run.max_hp = new_max.max(1);
                run.hp = run.hp.min(run.max_hp); // Creature.SetMaxHpInternal, including revival.
                for _ in 0..3 { self.add_card_to_deck(CardId::Wish)?; }
            }
            RelicId::DistinguishedCape => {
                // CurseCardPool does not override FilterThroughEpochs.
                // GetUnlockedCards -> CanBeGeneratedByModifiers -> Id order.
                let mut curses: Vec<_> = card_pools::cards(CardPool::Curse, self.is_multiplayer())?
                    .into_iter().filter(|&id| card_info(id, false).is_some_and(|c| c.gen_modifiers))
                    .collect();
                curses.sort_by_key(|id| id.name());
                for _ in 0..2 {
                    let index = self.run_ctx_mut().rngs.non_combat_generation.choice_index(curses.len());
                    self.add_card_to_deck(curses.remove(index))?;
                }
                for _ in 0..3 { self.add_card_to_deck(CardId::Apparition)?; }
            }
            RelicId::PreservedFog => {
                // CardSelectCmd.FromDeckGeneric auto-selects if all eligible
                // cards are required; otherwise suspend until removal, then Folly.
                let candidates = self.removable_deck_indices();
                let count = candidates.len().min(3);
                if count == 0 {
                    self.add_card_to_deck(CardId::Folly)?;
                } else {
                    self.begin_run_card_choice("relic.preserved_fog.pickup", "Choose 3 cards to remove",
                        &candidates, count, count, false,
                        RunChoiceEffect::RemoveAndAddCard(CardId::Folly), ChoiceResume::MapChoice);
                    if candidates.len() <= 3 {
                        let choice = self.pending_run_choice.take().unwrap();
                        self.apply_run_choice(choice, &(0..count).collect::<Vec<_>>())?;
                    }
                }
            }
            RelicId::WhisperingEarring | RelicId::Fiddle | RelicId::ChoicesParadox |
            RelicId::MusicBox | RelicId::LordsParasol | RelicId::JeweledMask => {}
            _ => return Err("Vakuu invalid relic"),
        }
        Ok(())
    }
}
