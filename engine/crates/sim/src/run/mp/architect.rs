use super::{MpRun, MpPhase};
use crate::{rng::{Rng,deterministic_hash64},run::events::{EventState,EventOption}};

impl MpRun {
    /// Whole-party outcome, after all seats have completed their local Proceed.
    pub fn observation_full_run_victory(&self) -> bool {
        self.phase == MpPhase::RunOver && self.full_run_victory
    }

    pub(super) fn enter_architect(&mut self) {
        self.world.current_room=Some("THE_ARCHITECT");
        self.phase=MpPhase::Event;
        self.native_event=Some(crate::identity::EventId::TheArchitect);
        for seat in 0..self.roster.players().len() {
            // EventModel.BeginEvent: nonshared events use the owner slot.
            let mut event=EventState::new(crate::identity::EventId::TheArchitect,Rng::new(
                self.world.run.rngs.seed.wrapping_add(deterministic_hash64("THE_ARCHITECT"))
                    .wrapping_add(seat as u64)));
            event.rng.choice_index(1);
            event.ints[0]=match self.roster.player(seat).unwrap().character {
                super::Character::Silent=>1,
                super::Character::Ironclad|super::Character::Necrobinder=>2,
                _=>3,
            };
            event.options.push(EventOption::new(if event.ints[0]>1{"advance"}else{"proceed"},"Continue",""));
            self.events[seat]=Some(event);
            self.finished_events[seat]=None;
            self.event_done[seat]=false;
        }
    }

    pub(super) fn choose_architect(&mut self,seat:usize,mut event:EventState) {
        if event.ints[0]>1 {
            event.ints[0]-=1;
            event.options.clear();
            event.options.push(EventOption::new(if event.ints[0]>1{"advance"}else{"proceed"},"Continue",""));
            self.events[seat]=Some(event);
        }else{
            self.events[seat]=Some(event);
            self.retire_event(seat);
            if self.event_done.iter().all(|done| *done) {
                self.full_run_victory = true;
                self.phase = MpPhase::RunOver;
            }
        }
    }
}
