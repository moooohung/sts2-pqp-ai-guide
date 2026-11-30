//! Symbiote.Approach / KillWithFire: recipient-owned deck selectors and event RNG.
//! The options and selectors run through the generic event flow
//! (`choose_event_option`, `event_card_modal`, `select_event_cards`); these
//! entry points keep the Symbiote-specific API on top of it.
use crate::identity::{EnchantmentId, EventId, EventOptionId};
use super::{MpPhase, MpRun};
use super::events::EventCardAction;
use crate::run::events::{self, EventOptionIdentity, EventState};

impl MpRun {
    pub(super) fn begin_symbiote(&mut self) -> Result<(), &'static str> {
        if self.world.run.act_index <= 0 { return Err("Symbiote is ineligible"); }
        for seat in 0..self.roster.players().len() {
            let p = self.roster.player(seat).unwrap();
            self.event_done[seat] = p.hp <= 0;
            self.events[seat] = if p.hp <= 0 { None } else {
                let mut event = events::initialize(EventId::Symbiote,
                    self.world.run.rngs.seed.wrapping_add(seat as u64),
                    p.gold, 0, p.hp, p.max_hp).ok_or("Symbiote initializer missing")?;
                // Symbiote.GenerateInitialOptions: APPROACH_LOCKED (null action)
                // when no Deck card can take Corrupted.
                let approach = !self.enchantable_event_cards(seat, "Corrupted", None).is_empty();
                for option in &mut event.options {
                    if option.option_id.is(EventOptionId::SymbioteInitialApproach) { option.enabled = approach; }
                }
                Some(event)
            };
        }
        Ok(())
    }

    /// Approach: FromDeckForEnchantment(Corrupted, 1); KillWithFire:
    /// FromDeckForTransformation(1) then TransformToRandom on the event Rng.
    /// One candidate is taken without a selector (CardSelectCmd, count <= MinSelect).
    pub(super) fn choose_symbiote(&mut self, seat: usize, event: EventState,
        option: EventOptionIdentity) -> Result<(), &'static str> {
        // The one-card modal below is Kill With Fire's Symbiote CardsVar.
        const _: () = assert!(crate::run::event_vars::symbiote::CARDS == 1);
        let (cards, action) = if option.is(EventOptionId::SymbioteInitialApproach) {
            (self.enchantable_event_cards(seat, "Corrupted", None), EventCardAction::Enchant(EnchantmentId::Corrupted, 1))
        } else {
            (self.transformable_event_cards(seat), EventCardAction::Transform)
        };
        self.events[seat] = Some(event);
        if cards.is_empty() {
            self.finish_event_seat(seat);
            return Ok(());
        }
        let single = cards.len() == 1;
        self.begin_event_card_modal(seat, cards, 1, 1, false, action)?;
        if single {
            let net = self.roster.player(seat).unwrap().net_id;
            self.select_event_cards(net, seat, &[0])?;
        }
        Ok(())
    }

    fn at_symbiote(&self, net_id: u64, seat: usize) -> Result<(), &'static str> {
        self.roster.actor(net_id, seat)?;
        if self.phase != MpPhase::Event || self.world.current_room != Some("SYMBIOTE") {
            return Err("not at Symbiote");
        }
        Ok(())
    }

    /// `option` indexes the page's options (Approach, Kill with Fire).
    pub fn choose_symbiote_option(&mut self, net_id: u64, seat: usize, option: usize)
        -> Result<(), &'static str> {
        self.at_symbiote(net_id, seat)?;
        let event = self.events[seat].as_ref().ok_or("event already finished")?;
        if self.event_card_modals[seat].is_some() { return Err("event selector already open"); }
        let chosen = event.options.get(option).ok_or("invalid event option")?;
        if !chosen.enabled { return Err("Symbiote Approach is locked"); }
        let enabled = event.options[..option].iter().filter(|o| o.enabled).count();
        self.choose_event_option(net_id, seat, enabled)
    }

    pub fn symbiote_choices(&self, net_id: u64, seat: usize) -> Result<Vec<u32>, &'static str> {
        self.at_symbiote(net_id, seat)?;
        let modal = self.event_card_modals[seat].as_ref().ok_or("event selector missing")?;
        Ok(modal.cards.iter().map(|c| c.instance_id).collect())
    }

    pub fn select_symbiote_card(&mut self, net_id: u64, seat: usize, instance: u32)
        -> Result<(), &'static str> {
        let index = self.symbiote_choices(net_id, seat)?.iter().position(|&id| id == instance)
            .ok_or("invalid event card")?;
        self.select_event_cards(net_id, seat, &[index])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::mp::{Character, PlayerSpec};

    fn event() -> MpRun {
        let specs = [PlayerSpec { net_id: 7, character: Character::Ironclad },
            PlayerSpec { net_id: 42, character: Character::Necrobinder }];
        let mut run = MpRun::new("73001", &specs, 0).unwrap();
        run.world.run.act_index = 1;
        run.world.run.total_floor = 20;
        run.world.current_room = Some("SYMBIOTE");
        run.phase = MpPhase::Event;
        run.begin_symbiote().unwrap();
        run
    }

    #[test]
    fn approach_and_transform_are_actor_bound_and_finish_only_the_recipient() {
        let mut run = event();
        assert!(run.choose_symbiote_option(7, 1, 0).is_err());
        run.choose_symbiote_option(42, 1, 0).unwrap();
        let choices = run.symbiote_choices(42, 1).unwrap();
        let foreign = run.roster.player(0).unwrap().deck[0].instance_id;
        assert!(run.select_symbiote_card(42, 1, foreign).is_err());
        run.select_symbiote_card(42, 1, choices[0]).unwrap();
        assert_eq!(run.phase, MpPhase::Event);
        let card = run.roster.player(1).unwrap().deck.iter().find(|c| c.instance_id == choices[0]).unwrap();
        assert!(card.enchantments.contains(&(crate::identity::EnchantmentId::Corrupted, 1)));
        let owner_deck: Vec<_> = run.roster.player(1).unwrap().deck.iter().map(|c| c.instance_id).collect();
        run.choose_symbiote_option(7, 0, 1).unwrap();
        let choices = run.symbiote_choices(7, 0).unwrap();
        let original = run.roster.player(0).unwrap().deck.iter().find(|c| c.instance_id == choices[0]).unwrap();
        let pool = super::super::super::card_pools::transformations(original, true).unwrap();
        let mut event_rng = crate::rng::Rng::for_model(run.world.run.rngs.seed, 0, "SYMBIOTE", 0);
        let expected = pool[event_rng.choice_index(pool.len())];
        let before = run.roster.player(0).unwrap().rngs.transformations.counter;
        let count = run.roster.player(0).unwrap().deck.len();
        run.select_symbiote_card(7, 0, choices[0]).unwrap();
        let p = run.roster.player(0).unwrap();
        assert_eq!(p.deck.len(), count);
        assert!(!p.deck.iter().any(|c| c.instance_id == choices[0]));
        assert_eq!(p.deck.last().unwrap().floor_added_to_deck, Some(20));
        assert_eq!(p.deck.last().unwrap().id, expected);
        assert_eq!(p.rngs.transformations.counter, before);
        assert_eq!(run.roster.player(1).unwrap().deck.iter().map(|c| c.instance_id).collect::<Vec<_>>(), owner_deck);
        assert_eq!(run.phase, MpPhase::Map);
    }

    #[test]
    fn locked_approach_cannot_open_a_selector_and_empty_transform_finishes() {
        let mut run = event();
        run.roster.player_mut(1).unwrap().deck.clear();
        run.begin_symbiote().unwrap();
        assert_eq!(run.choose_symbiote_option(42, 1, 0), Err("Symbiote Approach is locked"));
        assert!(run.symbiote_choices(42, 1).is_err());
        run.choose_symbiote_option(42, 1, 1).unwrap();
        assert!(run.choose_symbiote_option(42, 1, 1).is_err());
        assert_eq!(run.phase, MpPhase::Event);
    }
}
