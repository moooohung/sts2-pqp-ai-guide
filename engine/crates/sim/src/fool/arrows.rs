//! Ordered, player-owned arrow slots and per-applier Impaled state.
//! Authority: 0.114.0 ArrowCmd, ArrowSlot and ImpaledPower (not legacy r7).
use crate::card::CId;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ArrowStatus {
    #[default]
    Retrieved,
    Away,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArrowSlot {
    pub owner: CId,
    pub status: ArrowStatus,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Impaled {
    pub target: CId,
    pub applier: CId,
    pub arrows: Vec<usize>,
    pub hit_counter: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArrowState {
    pub owner: CId,
    pub arrows: Vec<ArrowSlot>,
    pub impaled: Vec<Impaled>,
}

/// Dislodging removes membership before the hook, but retrieves after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dislodged {
    pub slot: usize,
    pub target: CId,
}

impl ArrowState {
    pub fn new(owner: CId, slots: usize) -> Self {
        let mut state = Self { owner, arrows: Vec::new(), impaled: Vec::new() };
        for _ in 0..slots {
            state.gain_slot();
        }
        state
    }

    pub fn gain_slot(&mut self) -> usize {
        let index = self.arrows.len();
        self.arrows.push(ArrowSlot { owner: self.owner, status: ArrowStatus::Retrieved });
        index
    }

    pub fn available_count(&self) -> usize {
        self.arrows.iter().filter(|a| a.status == ArrowStatus::Retrieved).count()
    }

    /// TryShootArrow: AfterArrowShot must be invoked by the caller even for None.
    pub fn try_shoot(&mut self) -> Option<usize> {
        let slot = self.arrows.iter().rposition(|a| a.status == ArrowStatus::Retrieved)?;
        self.arrows[slot].status = ArrowStatus::Away;
        Some(slot)
    }

    pub fn is_impaled(&self, target: CId) -> bool {
        self.impaled.iter().any(|p| p.target == target)
    }

    /// Called AFTER the shot's complete attack/action and its hooks.
    /// The caller performs AfterArrowImpaled before resolving the target's death.
    pub fn impale(&mut self, slot: usize, target: CId) {
        assert_eq!(self.arrows[slot].status, ArrowStatus::Away);
        assert!(!self.impaled.iter().any(|p| p.arrows.contains(&slot)));
        let index = self.impaled.iter().position(|p| p.target == target)
            .unwrap_or_else(|| {
                self.impaled.push(Impaled {
                    target, applier: self.owner, arrows: Vec::new(), hit_counter: 3,
                });
                self.impaled.len() - 1
            });
        self.impaled[index].arrows.push(slot);
    }

    /// ImpaledPower counts powered attacks from cards this applier owns, not HP loss.
    /// Returning true asks the caller to dislodge one arrow, then remove an empty power.
    pub fn after_damage_received(&mut self, target: CId, source_owner: CId, powered: bool) -> bool {
        if !powered || source_owner != self.owner {
            return false;
        }
        let Some(power) = self.impaled.iter_mut().find(|p| p.target == target) else {
            return false;
        };
        power.hit_counter -= 1;
        if power.hit_counter > 0 {
            return false;
        }
        power.hit_counter = 3;
        true
    }

    pub fn begin_dislodge(&mut self, target: CId) -> Dislodged {
        let power = self.impaled.iter_mut().find(|p| p.target == target)
            .expect("This creature has no arrow to dislodge");
        assert!(!power.arrows.is_empty(), "There are no arrows to remove");
        let slot = power.arrows.remove(0);
        Dislodged { slot, target }
    }

    /// Only call after AfterArrowDislodged.
    pub fn finish_dislodge(&mut self, event: Dislodged) {
        self.retrieve(event.slot);
    }

    /// ArrowCmd.RetrieveArrow.
    pub fn retrieve(&mut self, slot: usize) {
        let arrow = &mut self.arrows[slot];
        assert_ne!(arrow.status, ArrowStatus::Retrieved, "This arrow has already been retrieved");
        arrow.status = ArrowStatus::Retrieved;
    }

    pub fn remove_if_no_arrows(&mut self, target: CId) {
        self.impaled.retain(|p| p.target != target || !p.arrows.is_empty());
    }
}
