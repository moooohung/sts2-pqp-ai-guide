//! The Fool's owner-indexed combat mechanics (original DLL v0.113.0).
pub mod arrows;
pub mod melody;
pub mod potions;
pub mod powers;
pub mod runtime;
pub mod specs;

pub use arrows::{ArrowSlot, ArrowState, ArrowStatus, Dislodged, Impaled};
pub use melody::{MelodyHistory, MelodyTags};
use crate::card::CId;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoolState {
    pub arrows: ArrowState,
    pub melody: MelodyHistory,
    pub arrow_shots: Vec<usize>,
    pub encore_cards: Vec<(crate::creature::PRef, Vec<crate::card::KRef>)>,
    pub sadness_generated: i32,
    pub chants: Vec<ChantState>,
    pub simpleton_pending: Vec<SimpletonPending>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChantState {
    pub card: crate::card::KRef,
    pub prefix: Vec<crate::card::KRef>,
    pub top: Vec<crate::card::KRef>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SimpletonPending {
    pub power: crate::creature::PRef,
    pub remaining: i32,
    pub depth: usize,
}

impl FoolState {
    pub fn new(owner: CId, base_slots: usize) -> Self {
        Self {
            arrows: ArrowState::new(owner, base_slots), melody: MelodyHistory::default(),
            arrow_shots: Vec::new(), encore_cards: Vec::new(),
            sadness_generated: 0, chants: Vec::new(), simpleton_pending: Vec::new(),
        }
    }
}

pub const STARTING_HP: i32 = 77;
pub const STARTING_GOLD: i32 = 99;
pub const BASE_ARROW_SLOTS: usize = 1;
pub const STARTING_DECK: [&str; 10] = [
    "STRIKE_FOOL", "STRIKE_FOOL", "STRIKE_FOOL", "STRIKE_FOOL", "STRIKE_FOOL",
    "DEFEND_FOOL", "DEFEND_FOOL", "DEFEND_FOOL", "DEFEND_FOOL", "FOOLISH_SHOT",
];
pub const STARTING_RELIC: &str = "SONG_BOW";
