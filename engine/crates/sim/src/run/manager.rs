//! Frozen-r7 `run/run_manager.py` foundation.
use crate::character::CardPool;
use crate::character::Character;
use crate::identity::{EncounterId, EventId, EventOptionId};

use arrayvec::ArrayVec;

use crate::card::Card;
use crate::combat::{Combat, REF_CACHE_WORDS, RunCtx, RunRngs};
use crate::relic::Relic;
use crate::rng::{INT_MAX, Rng, deterministic_hash64};
use crate::tables::*;

use super::catalog::*;
use super::events::{
    ChoiceResume, EventDescription, EventEffect, EventOption, EventState, RunCardChoice, RunChoiceCard,
    RunChoiceEffect, SphereItemKind, SphereState,
};
use super::events::native_identity::{EventOptionIdentity, EventOptionSelector};
use super::map::{ActMap, Coord, generate_act_map, generate_spoils_act_map};
use super::rooms::{GeneratedRooms, generate_rooms};
use super::seed_adapter::gym_seed_to_run_seed;
use super::{rest, shop, treasure};

mod event_choice;
mod event_effects;
mod event_entry;
mod card_rewards;
mod relic_bags;
mod reward_flow;
mod reward_generation;
mod deck_choices;
mod merchant;
mod rest_site;
mod transitions;
mod treasure_room;
#[cfg(test)]
mod event_choice_tests;

#[path = "relic_nr.rs"]
mod relic_nr;
#[cfg(test)]
#[path = "crystal_sphere_reroll_tests.rs"]
mod crystal_sphere_reroll_tests;
#[cfg(test)]
#[path = "nr_dispatch_tests.rs"]
mod nr_dispatch_tests;

#[cfg(test)]
#[path = "review_tests.rs"]
mod review_tests;
#[cfg(test)]
#[path = "reward_cycle_tests.rs"]
mod reward_cycle_tests;
#[cfg(test)]
#[path = "relic_run_owner_review_a_tests.rs"]
mod relic_run_owner_review_a_tests;
#[cfg(test)]
#[path = "relic_deck_owner_a_tests.rs"]
mod relic_deck_owner_a_tests;
#[cfg(test)]
#[path = "relic_review2_run_a_tests.rs"]
mod relic_review2_run_a_tests;
#[cfg(test)]
#[path = "hm_dispatch_review_tests.rs"]
mod hm_dispatch_review_tests;
#[cfg(test)]
#[path = "h4_dispatch_review_tests.rs"]
mod h4_dispatch_review_tests;
#[path = "conveyor.rs"]
pub(super) mod conveyor;
#[path = "future_potions.rs"]
mod future_potions;
#[path = "slippery_bridge.rs"]
pub(super) mod slippery_bridge;
#[cfg(test)]
#[path = "pickup_requester_tests.rs"]
mod pickup_requester_tests;
#[cfg(test)]
#[path = "merchant_potion_tests.rs"]
mod merchant_potion_tests;
#[path = "punch_off.rs"]
mod punch_off;
#[path = "tinker_time.rs"]
mod tinker_time;
#[path = "trial.rs"]
mod trial;
#[cfg(test)]
#[path = "owned_events_tests.rs"]
mod owned_events_tests;

#[cfg(test)]
#[path = "audit_run_tests.rs"]
mod audit_run_tests;

#[cfg(test)]
#[path = "solo_progression_tests.rs"]
mod solo_progression_tests;

const PLAYER_ID: i32 = 1;
const MAX_ACT_VISITS: usize = 32;
// SpireHost's VeteranProfile records one win and one loss for each of the six characters.
pub const VETERAN_NUMBER_OF_RUNS: i32 = 12;
#[cfg(test)]
mod template_cache_tests {
    use super::*;

    #[test]
    fn native_reward_ids_include_special_cards_and_removal() {
        let card = Card::from_factory(CardId::StrikeIronclad, false, 4).unwrap();
        let special = RewardItemKind::SpecialCard { owner: crate::combat::PLAYER, card };
        assert_eq!(special.native_kind(), crate::identity::RewardKind::SpecialCard);
        assert_eq!(RewardItemKind::CardRemoval { owner: crate::combat::PLAYER }.native_kind(),
            crate::identity::RewardKind::RemoveCard);
    }

}
#[cfg(test)]
#[path = "solo_fullrun_oracle_tests.rs"]
mod solo_fullrun_oracle_tests;
const MAX_MAP_HISTORY: usize = 96;
const UNKNOWN_BASE: [f32; 4] = [0.10, -1.00, 0.02, 0.03];
#[path = "neow_rewards.rs"]
mod neow_rewards;
#[path = "orobas.rs"]
pub(super) mod orobas;
#[cfg(test)]
#[path = "orobas_position_tests.rs"]
mod orobas_position_tests;
#[path = "pael.rs"]
mod pael;
#[path = "events/tezcatara.rs"]
mod tezcatara;
#[path = "events/darv.rs"]
mod darv;
#[cfg(test)]
#[path = "budget_selector_tests.rs"]
mod budget_selector_tests;
#[path = "events/reflections.rs"]
pub(in crate::run) mod reflections;
#[path = "events/battleworn_dummy.rs"]
pub(in crate::run) mod battleworn_dummy;
#[path = "replay_actions.rs"]
mod replay_actions;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunPhase {
    Event,
    MapChoice,
    Combat,
    CardReward,
    Treasure,
    Shop,
    RestSite,
    RunOver,
}

impl RunPhase {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Event => "EVENT",
            Self::MapChoice => "MAP_CHOICE",
            Self::Combat => "COMBAT",
            Self::CardReward => "CARD_REWARD",
            Self::Treasure => "TREASURE",
            Self::Shop => "SHOP",
            Self::RestSite => "REST_SITE",
            Self::RunOver => "RUN_OVER",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunActionKind {
    EventChoice,
    Move,
    LeaveShop,
    BuyCard,
    BuyRelic,
    BuyPotion,
    RemoveCard,
    RestOption,
    EndTurn,
    PlayCard,
    UsePotion,
    DiscardPotion,
    Choose,
    ConfirmChoice,
    Skip,
    PickCard,
    PickSpecialCard,
    RerollCardReward,
    SacrificeCardReward,
    PickCardBundle,
    SkipRewards,
    SkipPotion,
    PickPotion,
    SkipRelic,
    PickRelicReward,
    OpenReward,
    Collect,
}

/// Allocation-free action view. Fields not used by a kind stay at their sentinel value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunAction {
    pub kind: RunActionKind,
    /// Wire/replay compatibility spelling. Gameplay dispatch uses typed fields below.
    pub option_id: Option<&'static str>,
    pub event_option_id: Option<EventOptionIdentity>,
    pub rest_option: Option<rest::RestOptionKind>,
    pub label: Option<&'static str>,
    pub description: Option<&'static str>,
    dynamic_description: Option<EventDescription>,
    pub prompt: Option<&'static str>,
    pub enabled: bool,
    pub coord: Option<Coord>,
    pub point_type: Option<MapPointType>,
    pub slot_index: Option<usize>,
    pub target_player_id: Option<i32>,
    pub target_index: Option<usize>,
    pub target_name: Option<&'static str>,
    pub player_id: Option<i32>,
    pub hand_index: Option<usize>,
    pub card_id: Option<CardId>,
    pub cost: Option<i32>,
    pub price: Option<i32>,
    pub card_type_name: Option<&'static str>,
    pub on_sale: Option<bool>,
    pub relic_rarity: Option<RelicRarity>,
    pub potion_rarity: Option<PotionRarity>,
    pub enchantment_0: Option<(&'static str, i32)>,
    pub enchantment_1: Option<(&'static str, i32)>,
    pub index: Option<usize>,
    pub rarity: Option<CardRarity>,
    pub upgraded: Option<bool>,
    pub potion_id: Option<PotionId>,
    pub relic_id: Option<RelicId>,
    pub reward_index: Option<usize>,
    pub reward_type: Option<&'static str>,
    pub selected: Option<bool>,
    pub selected_count: Option<usize>,
    pub source_pile: Option<&'static str>,
    pub transition: Option<&'static str>,
    pub bundle_len: u8,
    pub bundle_card_ids: [Option<CardId>; 3],
    pub bundle_rarities: [Option<CardRarity>; 3],
    pub bundle_upgraded: [bool; 3],
}

impl RunAction {
    /// Boundary adapter for typed native commands and existing replay callers.
    pub fn new(kind: RunActionKind) -> Self {
        Self {
            kind,
            option_id: None,
            event_option_id: None,
            rest_option: None,
            label: None,
            description: None,
            dynamic_description: None,
            prompt: None,
            enabled: true,
            coord: None,
            point_type: None,
            slot_index: None,
            target_player_id: None,
            target_index: None,
            target_name: None,
            player_id: None,
            hand_index: None,
            card_id: None,
            cost: None,
            price: None,
            card_type_name: None,
            on_sale: None,
            relic_rarity: None,
            potion_rarity: None,
            enchantment_0: None,
            enchantment_1: None,
            index: None,
            rarity: None,
            upgraded: None,
            potion_id: None,
            relic_id: None,
            reward_index: None,
            reward_type: None,
            selected: None,
            selected_count: None,
            source_pile: None,
            transition: None,
            bundle_len: 0,
            bundle_card_ids: [None; 3],
            bundle_rarities: [None; 3],
            bundle_upgraded: [false; 3],
        }
    }

    pub fn description_text(&self) -> Option<String> {
        self.dynamic_description
            .map(EventDescription::render)
            .or_else(|| self.description.map(str::to_owned))
    }

    pub fn label_text(&self) -> Option<String> {
        self.label.map(|label| {
            if self.kind == RunActionKind::EventChoice && let Some(price) = self.price {
                format!("{label} ({price}g)")
            } else {
                label.to_owned()
            }
        })
    }
}

#[inline]
fn push_move_action(
    out: &mut Vec<RunAction>,
    coord: Coord,
    point_type: MapPointType,
) {
    let mut action = RunAction::new(RunActionKind::Move);
    action.coord = Some(coord);
    action.point_type = Some(point_type);
    out.push(action);
}

#[derive(Clone, Copy, Debug)]
pub struct RunOptions {
    /// Offline proof compatibility only: frozen r7 Kaleidoscope uses combat pools.
    /// C# Kaleidoscope.cs uses noncombat Other + NoCardPoolModifications.
    #[cfg(feature="selector-proof")]
    pub int1_training_reward_pools: bool,
    /// Live UI scheduling for training; use Sequential for installed-selector replays.
    pub choice_scheduling: crate::combat::ChoiceScheduling,
    /// The simulator's full-unlock card-pool mode; partial epochs are not yet ported.
    pub all_cards_unlocked: bool,
    /// Run-start profile input, not this run's earnings. Defaults to a fresh
    /// profile (0); explicitly supplying None still represents unknown progress.
    pub saved_wongo_points: Option<i32>,
    pub ascension: i32,
    pub dread: bool,
    pub hp_cheat: Option<i32>,
    pub discovered_underdocks: bool,
    /// Frozen r7 defaults missing unlock state to the first-run count (0).
    pub number_of_runs: i32,
    /// Frozen r7 wire lanes only: GoldRewards are claimed while the set is
    /// generated and the next reward modal opens by itself. The original
    /// NRewardsScreen keeps every reward a button until it is selected.
    /// Set by sts2_vecenv::SimLane (the r7 wire) and by tests replaying r7
    /// recordings (run_parity, modal_journals, pael); training sources keep false.
    pub legacy_reward_modals: bool,
    /// Training-only limit the original game does not have; see TRAINING_CARD_REWARD_REOPENS.
    pub limit_card_reward_reopens: bool,
}

/// Training-only limit the original game does not have. NRewardButton re-enables a
/// CardReward whose screen closed without a card, so the original game reopens it
/// without end and a policy preferring Open then Skip spends a game's whole decision
/// budget on one offer. With `limit_card_reward_reopens` (MpRun:
/// `limit_card_reward_reopens()`), a closed card reward reopens this many times, then
/// stays on the rewards screen unopenable. A closed offer no longer changes
/// (CardReward.cs:264 unsubscribes OnRelicObtained), so one reopen keeps every
/// outcome of the original game reachable: look, claim the other rewards, come back.
pub const TRAINING_CARD_REWARD_REOPENS: u8 = 1;

impl Default for RunOptions {
    fn default() -> Self {
        Self {
            #[cfg(feature="selector-proof")]
            int1_training_reward_pools: false,
            choice_scheduling: crate::combat::ChoiceScheduling::Live,
            all_cards_unlocked: true,
            saved_wongo_points: Some(0),
            ascension: 10,
            dread: false,
            hp_cheat: None,
            discovered_underdocks: true,
            number_of_runs: 0,
            legacy_reward_modals: false,
            limit_card_reward_reopens: false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct MapHistoryEntry {
    act_index: usize,
    map_point_type: MapPointType,
    room_type: RoomType,
    encounter_id: Option<EncounterId>,
}

#[derive(Clone, Debug)]
pub(super) struct RelicBags {
    pub(super) shared: [Vec<RelicId>; 4],
    pub(super) player: Vec<[Vec<RelicId>; 4]>,
}

impl RelicBags {
    fn remove_obtained(&mut self, owner: usize, id: RelicId) -> Result<(), &'static str> {
        // C# RelicCmd.Obtain removes only the owner's bag and the shared bag.
        let player = self.player.get_mut(owner).ok_or("relic bag: missing owner")?;
        if !RELIC_INFO[id.index()].stackable {
            for bag in player.iter_mut().chain(self.shared.iter_mut()) {
                bag.retain(|entry| *entry != id);
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
struct ActRuntime {
    def: &'static ActDef,
    rooms: GeneratedRooms,
    map: Option<ActMap>,
    normal_cursor: usize,
    elite_cursor: usize,
    event_cursor: usize,
}

#[derive(Clone, Debug)]
enum CardRewardRerollOptions {
    Encounter(RoomType),
    Noncombat {
        character: crate::character::CardPool,
        count: usize,
        rarity: Option<CardRarity>,
        roll_upgrade: bool,
        modify_pool: bool,
    },
    Uniform { character: crate::character::CardPool, count: usize, rarity: CardRarity },
    FuturePotions { rarity: CardRarity, kind: CardType },
    CrystalSphere(CardRarity),
    EmptyPool,
}

/// C# CardReward.OnSelect's chosenCardIds and Reroll's _hasBeenRerolled;
/// exposed as r7 CardReward.cards_picked / rerolls_used counters.
/// `ignores_obtained_relics`: CardReward.OnRelicObtained is unsubscribed. Only
/// the generated-options constructor subscribes, and OnSelect/OnSkipped
/// unsubscribe, so a closed card screen no longer reacts to a later relic.
/// `screen_closes`: Skips that closed the screen, for TRAINING_CARD_REWARD_REOPENS.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct CardRewardProgress { cards_picked: u32, rerolls_used: u32, ignores_obtained_relics: bool, screen_closes: u8 }

#[derive(Clone, Debug)]
enum RewardItemKind {
    /// GoldReward (RewardsSetIndex 1): PlayerCmd.GainGold runs on selection.
    Gold(i32),
    Potion(PotionId),
    Relic(RelicId),
    SpecialCard { owner: crate::card::CId, card: Card },
    CardRemoval { owner: crate::card::CId },
    Card {
        cards: ArrayVec<Card, 4>,
        closed: bool,
        reroll: Option<CardRewardRerollOptions>,
        progress: CardRewardProgress,
    },
    CardBundles {
        bundles: ArrayVec<ArrayVec<Card, 3>, 2>,
    },
}

include!(concat!(env!("OUT_DIR"), "/gen_manager_identity.rs"));

#[derive(Clone, Debug)]
struct RewardItem {
    kind: RewardItemKind,
    consumed: bool,
    skippable: bool,
    skip_completes: bool,
    add_injury_after: bool,
    neows_bones_final: bool,
}

#[derive(Clone, Debug, Default)]
struct RewardState {
    sphere_rng: Option<Rng>,
    // ToyBox.cs AfterObtained offers a homogeneous set of wax RelicRewards.
    wax_relics: bool,
    // Frozen rewards-screen order (Potion=2, Relic=3, Card=5).
    items: Vec<RewardItem>,
    // Index into items; None means the rewards container itself is active.
    active: Option<usize>,
    // OfferCustom potion sets remain button containers between selections.
    stay_in_container: bool,
}

#[derive(Clone, Copy, Debug)]
struct NeowChoice {
    option_id: super::EventOptionIdentity,
    relic: RelicId,
}

pub(super) fn multiplayer_neow_offers(seed: u64) -> [RelicId; 3] {
    RunManager::generate_neow_choices_for_party(seed, true).map(|choice| choice.relic)
}

pub(super) fn multiplayer_neow_event(seed: u64) -> ([RelicId; 3], Rng) {
    let (choices, rng) = RunManager::generate_neow_event_for_party(seed, true);
    (choices.map(|choice| choice.relic), rng)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RunDeckChoiceKind {
    Smith { rest_option: usize },
    ShopRemove { gold_spent: i32 },
    Cook { rest_option: usize },
}

#[derive(Clone, Debug)]
struct RunDeckChoice {
    kind: RunDeckChoiceKind,
    candidates: Vec<usize>,
    selected: Vec<usize>,
}

#[cfg(test)]
#[path = "ordered_choice_tests.rs"]
mod ordered_choice_tests;

/// Owned semantic selector snapshot. Indices retain toggle order, not deck order.
/// This contains no encoded rows, vocabulary IDs, masks or routing/sort keys.
#[derive(Clone, Debug)]
pub struct ObservationRunChoice {
    pub source: Option<&'static str>,
    pub prompt: &'static str,
    pub options: Vec<ObservationChoiceCard>,
    pub selected_in_order: Vec<usize>,
    pub min_choices: usize,
    pub max_choices: usize,
    pub allow_skip: bool,
    pub single_select: bool,
    pub is_multi: bool,
    pub can_confirm: bool,
    pub generated_cards: Vec<Card>,
    pub operation: ObservationChoiceOperation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObservationChoiceOperation {
    AddCards,
    Upgrade,
    Enchant { name: &'static str, amount: i32 },
    Unsupported,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ObservationChoiceCard {
    pub instance_id: u32,
    pub card_id: CardId,
    pub source_pile: &'static str,
}

#[derive(Clone, Debug)]
pub struct RunManager {
    // C# Player.Character.CardPool. This run constructor creates Ironclad;
    // keep ownership explicit rather than deriving it from cross-color cards.
    character: crate::character::Character,
    /// Native constructor identity retained for read-only observation queries.
    native_character: super::mp::Character,
    // C# RunState.Players.Count; persists across combat ownership transfers.
    player_count: usize,
    fixture_seed: u64,
    master_seed: u64,
    options: RunOptions,
    phase: RunPhase,
    full_run_victory: bool,
    /// Distinguish the initial display marker from a refusal after dispatch.
    native_decision_started: bool,
    /// Fail-closed marker. The lane must stop when this is `Some`.
    pub unported: Option<&'static str>,
    run: Option<RunCtx>,
    initial_run: RunCtx,
    combat: Option<Combat>,
    encounter_id: Option<EncounterId>,
    manager_rng: Rng,
    map_rngs: Vec<Rng>,
    acts: Vec<ActRuntime>,
    current_act: usize,
    current_point: u8,
    act_floor: i32,
    visited_points: ArrayVec<u8, MAX_ACT_VISITS>,
    map_history: ArrayVec<MapHistoryEntry, MAX_MAP_HISTORY>,
    win_history: observation_history::ObservationWinHistory,
    unknown_odds: [f32; 4],
    relic_bags: RelicBags,
    card_rarity_offset: f32,
    potion_reward_odds: f32,
    reward: RewardState,
    // Suspended RewardsSet continuations; the bool requests Neow's Bones' final curse.
    reward_parents: Vec<(RewardState, bool)>,
    treasure_relic: Option<RelicId>,
    /// NTreasureRoom's chest was clicked (OpenChest); its relic buttons are then offered.
    treasure_opened: bool,
    shop: shop::ShopState,
    shop_removals_used: u32,
    rest: rest::RestState,
    run_choice: Option<RunDeckChoice>,
    reward_returns_to_rest: bool,
    punch_off_combat: bool,
    fake_merchant_loot: Vec<RelicId>,
    parasol_next_relic: Option<usize>,
    lantern_key_reward: Option<Card>,
    awaiting_next_act: bool,
    neow: [NeowChoice; 3],
    // sim_r1_events: current event and run-layer deck modal.
    current_event: Option<EventState>,
    // Read-only replay provenance for events the native driver finishes eagerly.
    replay_event: Option<EventState>,
    pending_run_choice: Option<RunCardChoice>,
    visited_event_ids: ArrayVec<crate::identity::EventId, 64>,
    wongo_points_earned: i32,
}

#[path = "native_view.rs"]
pub mod native_view;
#[path = "observation_history.rs"]
pub(crate) mod observation_history;
#[path = "observation_map.rs"]
pub mod observation_map;
#[path = "determinize_run.rs"]
mod determinize_run;
#[path = "merchant_fixture.rs"]
pub mod merchant_fixture;
#[path = "screen_fixture.rs"]
pub mod screen_fixture;
#[path = "choice_fixtures.rs"]
pub mod choice_fixtures;
#[path = "replay_view_solo.rs"]
mod replay_view;
#[path = "native_public_v2.rs"]
pub mod native_public_v2;

fn relic_ids(names: &[&str]) -> Vec<RelicId> {
    names
        .iter()
        .map(|name| RelicId::from_name(name).unwrap_or_else(|| panic!("unknown relic {name}")))
        .collect()
}

fn make_run_rngs(master_seed: u64) -> RunRngs {
    let seed = deterministic_hash64(&master_seed.to_string());
    make_run_rngs_from_numeric_seed(seed)
}

fn make_run_rngs_from_numeric_seed(seed: u64) -> RunRngs {
    let player_seed = seed;
    RunRngs {
        seed,
        up_front: Rng::named(seed, "up_front"),
        shuffle: Rng::named(seed, "shuffle"),
        unknown_map_point: Rng::named(seed, "unknown_map_point"),
        combat_card_generation: Rng::named(seed, "combat_card_generation"),
        combat_potion_generation: Rng::named(seed, "combat_potion_generation"),
        combat_card_selection: Rng::named(seed, "combat_card_selection"),
        combat_energy_costs: Rng::named(seed, "combat_energy_costs"),
        combat_targets: Rng::named(seed, "combat_targets"),
        monster_ai: Rng::named(seed, "monster_ai"),
        niche: Rng::named(seed, "niche"),
        combat_orbs: Rng::named(seed, "combat_orbs"),
        treasure_room: Rng::named(seed, "treasure_room_relics"),
        rewards: Rng::named(player_seed, "rewards"),
        shops: Rng::named(player_seed, "shops"),
        transformations: Rng::named(player_seed, "transformations"),
        non_combat_generation: Rng::named(player_seed, "non_combat_generation"),
    }
}

#[cfg(test)]
#[test]
fn numeric_seed_matches_existing_solo_adapter() {
    use super::mp::Character;
    for seed in [1, 73003, 4_100_000] {
        for character in [Character::Ironclad, Character::Silent, Character::Defect,
            Character::Necrobinder, Character::Regent] {
            for ascension in [0, 10] {
                let options = RunOptions { ascension, ..RunOptions::default() };
                let original = RunManager::new_for_character(seed, options, character);
                let derived = deterministic_hash64(&gym_seed_to_run_seed(seed).to_string());
                let mut numeric = RunManager::from_numeric_seed(derived, options, character);
                // Adapter bookkeeping is not part of the original game's state.
                numeric.fixture_seed = original.fixture_seed;
                numeric.master_seed = original.master_seed;
                numeric.manager_rng = original.manager_rng.clone();
                assert_eq!(format!("{original:?}"), format!("{numeric:?}"));
            }
        }
    }
}

fn neow_label(id: RelicId) -> &'static str {
    match id {
        RelicId::ArcaneScroll => "Arcane Scroll",
        RelicId::BoomingConch => "Booming Conch",
        RelicId::FishingRod => "Fishing Rod",
        RelicId::GoldenPearl => "Golden Pearl",
        RelicId::Kaleidoscope => "Kaleidoscope",
        RelicId::LeadPaperweight => "Lead Paperweight",
        RelicId::LostCoffer => "Lost Coffer",
        RelicId::MassiveScroll => "Massive Scroll",
        RelicId::NeowsTorment => "Neows Torment",
        RelicId::NewLeaf => "New Leaf",
        RelicId::PhialHolster => "Phial Holster",
        RelicId::PreciseScissors => "Precise Scissors",
        RelicId::ScrollBoxes => "Scroll Boxes",
        RelicId::WingedBoots => "Winged Boots",
        RelicId::LavaRock => "Lava Rock",
        RelicId::SmallCapsule => "Small Capsule",
        RelicId::NutritiousOyster => "Nutritious Oyster",
        RelicId::StoneHumidifier => "Stone Humidifier",
        RelicId::NeowsTalisman => "Neows Talisman",
        RelicId::Pomander => "Pomander",
        RelicId::CursedPearl => "Cursed Pearl",
        RelicId::DowsingRod => "Dowsing Rod",
        RelicId::HeftyTablet => "Hefty Tablet",
        RelicId::LargeCapsule => "Large Capsule",
        RelicId::LeafyPoultice => "Leafy Poultice",
        RelicId::NeowsBones => "Neows Bones",
        RelicId::NeowsSacrifice => "Neows Sacrifice",
        RelicId::PrecariousShears => "Precarious Shears",
        RelicId::SilkenTress => "Silken Tress",
        RelicId::SilverCrucible => "Silver Crucible",
        _ => id.name(),
    }
}

/// ColorfulPhilosophers.CardPoolColorOrder (0.113.0 `Models/Events/ColorfulPhilosophers.cs:18-26`);
/// UnlockState.all unlocks every pool, the Fool's included.
pub(super) const PHILOSOPHER_POOL_ORDER: [Character; 6] = [Character::Necrobinder, Character::Ironclad,
    Character::Regent, Character::Fool, Character::Silent, Character::Defect];

fn philosopher_label(pool: Character) -> &'static str {
    match pool {
        Character::Necrobinder => "Necrobinder Philosopher",
        Character::Ironclad => "Ironclad Philosopher",
        Character::Regent => "Regent Philosopher",
        Character::Fool => "Fool Philosopher",
        Character::Silent => "Silent Philosopher",
        Character::Defect => "Defect Philosopher",
    }
}

fn philosopher_description(pool: Character) -> &'static str {
    match pool {
        Character::Necrobinder => "Card rewards from Necrobinder pool",
        Character::Ironclad => "Card rewards from Ironclad pool",
        Character::Regent => "Card rewards from Regent pool",
        Character::Fool => "Card rewards from Fool pool",
        Character::Silent => "Card rewards from Silent pool",
        Character::Defect => "Card rewards from Defect pool",
    }
}

impl RunManager {
    pub fn new(seed: u64, options: RunOptions) -> Self {
        Self::new_for_character(seed,options,super::mp::Character::Ironclad)
    }

    pub fn new_for_character(seed:u64,options:RunOptions,character:super::mp::Character)->Self {
        let master_seed = gym_seed_to_run_seed(seed);
        let rngs = make_run_rngs(master_seed);
        Self::initialize(seed, master_seed, rngs, options, character)
    }

    /// Original RunRngSet.cs:55-87 derives a numeric seed once from user text,
    /// then constructs named streams directly. This bypasses only the Gym
    /// seed adapter; it does not load checkpoints or repair RNG counters.
    /// Legacy `old` text has distinct shared/player seeds and is not covered.
    pub fn from_numeric_seed(seed:u64,options:RunOptions,character:super::mp::Character)->Self {
        Self::initialize(seed, seed, make_run_rngs_from_numeric_seed(seed), options, character)
    }

    fn initialize(seed:u64,master_seed:u64,rngs:RunRngs,mut options:RunOptions,character:super::mp::Character)->Self {
        // NDreadScreen.cs:444 and NCustomRunScreen.cs:483,505 start Dread at ascension 10.
        if options.dread { options.ascension = 10; }
        let run_seed = rngs.seed;

        let mut deck = Vec::with_capacity(24);
        let mut next_card_id = 0u32;
        let (starting_hp,strikes,strike,defend,extra,starting)=character.starting();
        for _ in 0..strikes {
            next_card_id += 1;
            deck.push(Card::from_factory(strike, false, next_card_id).unwrap());
        }
        let defends=super::mp::starting_defends(character);
        for _ in 0..defends {
            next_card_id += 1;
            deck.push(Card::from_factory(defend, false, next_card_id).unwrap());
        }
        for &id in extra {
            next_card_id += 1;
            deck.push(Card::from_factory(id, false, next_card_id).unwrap());
        }
        // Player.PopulateStartingDeck assigns provenance before PopulateDeck,
        // identically for every character (not only Silent).
        for card in &mut deck {card.floor_added_to_deck=Some(1);}

        let max_hp = options.hp_cheat.unwrap_or(starting_hp);
        // C# Player.PopulateStartingRelics: starting relic provenance is floor 1.
        let mut starting_relic = Relic::new(starting);
        starting_relic.floor_added_to_deck = 1;
        let mut run = RunCtx {
            choice_scheduling: options.choice_scheduling,
            all_cards_unlocked: Some(options.all_cards_unlocked),
            rngs,
            ascension: options.ascension,
            game_mode: if options.dread { crate::dread::GameMode::Dread } else { crate::dread::GameMode::Standard },
            dominion: None,
            act_index: 0,
            total_floor: 0,
            coord: None,
            room_type: RoomType::Event,
            gold: 99,
            extra_gold_reward: 0,
            max_hp,
            hp: max_hp,
            max_energy: 3,
            max_potion_slots: 3,
            base_orb_slots: if character==super::mp::Character::Defect {3}else{0},
            deck,
            relics: vec![starting_relic],
            potions: Vec::with_capacity(3),
            next_card_id,
            // C# RunState.CreateCard/AddCard owns cards per run; ModelDb's canonical
            // cache does not allocate process-wide mutable-card identities. Keep
            // this r7 identity-compatibility cache local, never warmed by another run.
            ref_cache: [0; REF_CACHE_WORDS],
            paels_tooth_cards: Vec::new(),
        };

        // r7 initialize_run: shared bag, player bag, ascension, all room sequences.
        let mut shared = [
            relic_ids(SHARED_RELICS_COMMON),
            relic_ids(SHARED_RELICS_UNCOMMON),
            relic_ids(SHARED_RELICS_RARE),
            relic_ids(SHARED_RELICS_SHOP),
        ];
        // run: run_state.py:_populate_shared_relic_grab_bag. Registry insertion order is
        // UNCOMMON, COMMON, RARE, SHOP, EVENT, ANCIENT. The latter two are not treasure pools,
        // but their shuffles are still part of the frozen UpFront RNG schedule.
        for i in [1usize, 0, 2, 3] {
            run.rngs.up_front.shuffle(&mut shared[i]);
        }
        let mut shared_event = relic_ids(&["FRESNEL_LENS"]);
        run.rngs.up_front.shuffle(&mut shared_event);
        let mut shared_ancient_relics = relic_ids(&["LOOMING_FRUIT", "VERY_HOT_COCOA"]);
        run.rngs.up_front.shuffle(&mut shared_ancient_relics);
        let mut player = [
            relic_ids(IRON_RELICS_COMMON),
            relic_ids(IRON_RELICS_UNCOMMON),
            relic_ids(IRON_RELICS_RARE),
            relic_ids(IRON_RELICS_SHOP),
        ];
        if character!=super::mp::Character::Ironclad {
            // Character RelicPool.GenerateAllRelics insertion order; shared pools
            // retain their canonical order before owner-specific append.
            let own=relic_ids(super::mp::MpWorld::character_relic_names(character));
            player=[relic_ids(SHARED_RELICS_COMMON),relic_ids(SHARED_RELICS_UNCOMMON),
                relic_ids(SHARED_RELICS_RARE),relic_ids(SHARED_RELICS_SHOP)];
            for (i,rarity) in [RelicRarity::Common,RelicRarity::Uncommon,RelicRarity::Rare,RelicRarity::Shop]
                .into_iter().enumerate() {
                player[i].extend(own.iter().copied().filter(|id|RELIC_INFO[id.index()].rarity==rarity));
            }
        }
        // run: run_state.py:PlayerState.populate_relic_grab_bag; same registry rarity order.
        for i in [1usize, 0, 2, 3] {
            run.rngs.up_front.shuffle(&mut player[i]);
        }

        if options.ascension >= 4 {
            run.max_potion_slots = (run.max_potion_slots - 1).max(0);
        }
        if options.ascension >= 5 {
            // r7 creates the curse first (id 11), then replaces its instance id with
            // new_card_instance_id_after(deck) (id 12).
            run.next_card_id += 1;
            run.next_card_id += 1;
            let mut bane = Card::from_factory(CardId::AscendersBane, false, run.next_card_id).unwrap();
            bane.floor_added_to_deck = Some(1);
            run.deck.push(bane);
        }
        let initial_run=run.clone();
        let first = if options.discovered_underdocks {
            let mut select = Rng::named(run_seed, "act_selection");
            if select.choice_index(2) == 0 {
                &ACT0
            } else {
                &ACT1
            }
        } else {
            &ACT1
        };
        let act_defs: [&'static ActDef; 3] = [first, &ACT2, &ACT3];

        let mut shared_ancients = SHARED_ANCIENTS.to_vec();
        run.rngs.up_front.shuffle(&mut shared_ancients);
        let mut shared_by_act: [Vec<EventId>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        for slot in shared_by_act.iter_mut().skip(1) {
            let count = run
                .rngs
                .up_front
                .next_int_exclusive(0, shared_ancients.len() as i64 + 1)
                as usize;
            slot.extend(shared_ancients.drain(..count));
        }
        let mut acts = Vec::with_capacity(3);
        for (i, def) in act_defs.into_iter().enumerate() {
            let rooms = generate_rooms(
                def,
                &mut run.rngs.up_front,
                &shared_by_act[i],
                options.ascension >= 10 && i == 2,
            );
            acts.push(ActRuntime {
                def,
                rooms,
                map: None,
                normal_cursor: 0,
                elite_cursor: 0,
                event_cursor: 0,
            });
        }
        if options.dread {
            // DreadRunModel.ApplyCurrentDominion selects SecondBossEncounter first.
            let boss = acts[0].rooms.second_boss.unwrap_or(acts[0].rooms.boss);
            run.dominion = crate::dread::Dominion::for_encounter(boss);
        }

        let mut map_rngs = (0..3)
            .map(|i| Rng::named(run_seed, &format!("act_{}_map", i + 1)))
            .collect::<Vec<_>>();
        let map = generate_act_map(
            acts[0].def.num_rooms,
            &mut map_rngs[0],
            options.ascension,
            0,
        );
        let start = map.start;
        let start_coord = map.points[start as usize].coord;
        let start_point_type = map.points[start as usize].point_type;
        acts[0].map = Some(map);

        // _enter_neow: visit row 0, then set hp=0 and heal 80% of missing HP at A2+.
        run.total_floor = 1;
        run.coord = Some((start_coord.col, start_coord.row));
        run.room_type = RoomType::Event;
        run.hp = 0;
        let heal = if options.ascension >= 2 {
            (run.max_hp as f64 * 0.8) as i32
        } else {
            run.max_hp
        };
        run.hp = (run.hp + heal).min(run.max_hp);

        let neow = Self::generate_neow_choices(run_seed);
        // r7 `_enter_ancient` advances the regular event cursor once even
        // though the ancient itself comes from the ancient slot. Neow enters
        // through that path at run start.
        acts[0].event_cursor = 1;
        let mut visited_points = ArrayVec::new();
        visited_points.push(start);
        let mut map_history = ArrayVec::new();
        // run: run/run_state.py:1905
        map_history.push(MapHistoryEntry {
            act_index: 0,
            map_point_type: start_point_type,
            room_type: RoomType::Event,
            encounter_id: None,
        });
        Self {
            fixture_seed: seed,
            master_seed,
            character: character,
            native_character: character,
            player_count: 1,
            options,
            phase: RunPhase::Event,
            full_run_victory: false,
            native_decision_started: false,
            unported: Some(if options.all_cards_unlocked { "EVENT:Neow" } else {
                "partial card unlock configuration is not ported"
            }),
            run: Some(run),
            initial_run,
            combat: None,
            encounter_id: None,
            manager_rng: Rng::new(master_seed.wrapping_add(9_999)),
            map_rngs,
            acts,
            current_act: 0,
            current_point: start,
            act_floor: 1,
            visited_points,
            map_history,
            win_history: observation_history::ObservationWinHistory::default(),
            unknown_odds: UNKNOWN_BASE,
            relic_bags: RelicBags { shared, player: vec![player] },
            card_rarity_offset: -0.05,
            potion_reward_odds: 0.40,
            reward: RewardState::default(),
            reward_parents: Vec::new(),
            treasure_relic: None,
            treasure_opened: false,
            shop: shop::ShopState::default(),
            shop_removals_used: 0,
            rest: rest::RestState::default(),
            run_choice: None,
            reward_returns_to_rest: false,
            punch_off_combat: false,
            fake_merchant_loot: Vec::new(),
            parasol_next_relic: None,
            lantern_key_reward: None,
            awaiting_next_act: false,
            neow,
            current_event: None,
            replay_event: None,
            pending_run_choice: None,
            visited_event_ids: ArrayVec::new(),
            wongo_points_earned: 0,
        }
    }

    fn generate_neow_choices(run_seed: u64) -> [NeowChoice; 3] {
        Self::generate_neow_choices_for_party(run_seed, false)
    }

    fn generate_neow_choices_for_party(run_seed: u64, multiplayer: bool) -> [NeowChoice; 3] {
        Self::generate_neow_event_for_party(run_seed, multiplayer).0
    }

    fn generate_neow_event_for_party(run_seed: u64, multiplayer: bool) -> ([NeowChoice; 3], Rng) {
        let mut rng = Rng::new(run_seed.wrapping_add(deterministic_hash64("NEOW")));
        let cursed_names = [
            "CURSED_PEARL",
            "DOWSING_ROD",
            "HEFTY_TABLET",
            "LARGE_CAPSULE",
            "LEAFY_POULTICE",
            "NEOWS_BONES",
            "NEOWS_SACRIFICE",
            "PRECARIOUS_SHEARS",
            "SILKEN_TRESS",
            "SILVER_CRUCIBLE",
        ];
        // SilverCrucible.IsAllowed:83 restricts it to a one-player run.
        let cursed_names: Vec<_> = cursed_names.into_iter()
            .filter(|name| !multiplayer || *name != "SILVER_CRUCIBLE").collect();
        let cursed =
            RelicId::from_name(cursed_names[rng.choice_index(cursed_names.len())]).unwrap();
        let mut positive = relic_ids(&[
            "ARCANE_SCROLL",
            "BOOMING_CONCH",
            "FISHING_ROD",
            "GOLDEN_PEARL",
            "KALEIDOSCOPE",
            "LEAD_PAPERWEIGHT",
            "LOST_COFFER",
            "MASSIVE_SCROLL",
            "NEOWS_TORMENT",
            "NEW_LEAF",
            "PHIAL_HOLSTER",
            "PRECISE_SCISSORS",
            "SCROLL_BOXES",
            "WINGED_BOOTS",
        ]);
        let remove = |v: &mut Vec<RelicId>, id| v.retain(|x| *x != id);
        match cursed {
            RelicId::CursedPearl => remove(&mut positive, RelicId::GoldenPearl),
            RelicId::HeftyTablet => remove(&mut positive, RelicId::ArcaneScroll),
            RelicId::PrecariousShears => remove(&mut positive, RelicId::PreciseScissors),
            RelicId::LeafyPoultice => remove(&mut positive, RelicId::NewLeaf),
            RelicId::NeowsSacrifice => {
                remove(&mut positive, RelicId::PhialHolster);
                remove(&mut positive, RelicId::LostCoffer);
            }
            _ => {}
        }
        if cursed != RelicId::LargeCapsule {
            positive.push(if rng.next_bool() {
                RelicId::LavaRock
            } else {
                RelicId::SmallCapsule
            });
        }
        positive.push(if rng.next_bool() {
            RelicId::NutritiousOyster
        } else {
            RelicId::StoneHumidifier
        });
        positive.push(if rng.next_bool() {
            RelicId::NeowsTalisman
        } else {
            RelicId::Pomander
        });
        // MassiveScroll.IsAllowed and WingedBoots.IsAllowed have opposite
        // player-count constraints; apply them before the Neow shuffle.
        remove(&mut positive, if multiplayer { RelicId::WingedBoots } else { RelicId::MassiveScroll });
        // ScrollBoxes and Kaleidoscope are available under the exporter profile.
        rng.shuffle(&mut positive);
        ([
            NeowChoice {
                option_id: super::EventOptionIdentity::neow(0),
                relic: positive[0],
            },
            NeowChoice {
                option_id: super::EventOptionIdentity::neow(1),
                relic: positive[1],
            },
            NeowChoice {
                option_id: super::EventOptionIdentity::neow(2),
                relic: cursed,
            },
        ], rng)
    }

    #[inline]
    pub fn phase(&self) -> RunPhase {
        self.phase
    }
    #[inline]
    pub fn fixture_seed(&self) -> u64 {
        self.fixture_seed
    }
    #[inline]
    pub fn master_seed(&self) -> u64 {
        self.master_seed
    }
    #[inline]
    pub fn manager_rng_counter(&self) -> u64 {
        self.manager_rng.counter
    }
    #[inline]
    pub fn map_rng_counter(&self, act: usize) -> Option<u64> {
        self.map_rngs.get(act).map(|r| r.counter)
    }
    #[inline]
    pub fn act_floor(&self) -> i32 {
        self.act_floor
    }
    #[inline]
    pub fn current_act_index(&self) -> usize {
        self.current_act
    }
    #[inline]
    pub fn combat(&self) -> Option<&Combat> {
        self.combat.as_ref()
    }
    pub fn record_replay_combat(&mut self, recorder: &crate::between::Recorder) {
        if let Some(combat) = &mut self.combat { recorder.record_combat(combat); }
    }
    /// Exact room model identity retained through its post-combat rewards.
    pub fn observation_encounter_id(&self) -> Option<&str> {
        self.encounter_id.map(EncounterId::name)
    }
    /// Public current-map boss only; never expose a future act's rooms.
    pub fn public_act1_boss(&self) -> Option<&'static str> {
        (self.current_act == 0 && self.acts[0].map.is_some())
            .then(|| self.acts[0].rooms.boss.name())
    }
    /// Read-only currently visible map; never generates/resolves hidden rooms.
    pub fn visible_map(&self) -> Option<&ActMap> {
        self.acts[self.current_act].map.as_ref()
    }
    /// Lane observation adapter; does not advance the run or bypass its phase.
    /// The caller supplies the exact public boss and choice-prompt context.
    pub fn write_combat_observation(
        &mut self,
        context: &crate::obs::CombatObservationContext<'_>,
        buffers: &mut crate::obs::ObsBuffers<'_>,
        slots: &mut crate::obs::ActionSlots,
    ) -> Result<(), crate::obs::ObsError> {
        if matches!(self.phase, RunPhase::Event | RunPhase::MapChoice) {
            let actions = self.available_actions();
            return crate::obs::write_neow_obs(self, &actions, context, buffers, slots);
        }
        if self.phase != RunPhase::Combat {
            return Err(crate::obs::ObsError::UnsupportedState(self.phase.name()));
        }
        let combat = self.combat.as_mut().ok_or(
            crate::obs::ObsError::UnsupportedState("combat phase without combat"))?;
        crate::obs::write_combat_obs_and_mask(combat, context, buffers, slots)
    }
    #[cfg(feature = "selector-proof")]
    pub fn write_combat_proof_observation(
        &mut self,
        context: &crate::obs::CombatObservationContext<'_>,
        buffers: &mut crate::obs::ObsBuffers<'_>,
        slots: &mut crate::obs::ActionSlots,
    ) -> Result<(), crate::obs::ObsError> {
        if self.phase != RunPhase::Combat {
            return Err(crate::obs::ObsError::UnsupportedState(self.phase.name()));
        }
        let combat = self.combat.as_mut().ok_or(
            crate::obs::ObsError::UnsupportedState("combat phase without combat"))?;
        crate::obs::write_combat_proof_obs_and_mask(combat, context, buffers, slots)
    }
    #[inline]
    pub fn current_event_id(&self) -> Option<&'static str> {
        self.current_event.as_ref().map(|event| event.id.name())
    }

    /// Retained numeric event identity; NativeObsV1 does not tokenize the legacy name.
    pub fn native_event_id(&self) -> Option<crate::identity::EventId> {
        self.current_event.as_ref().map(|event| event.id)
    }

    /// Typed displayed ancient offer; no label parsing or RNG consumption.
    pub fn observation_ancient_relic(&self, option_id: &str) -> Option<RelicId> {
        let event = self.current_event.as_ref()?;
        if !matches!(event.id, EventId::Tezcatara | EventId::Orobas | EventId::Pael | EventId::Vakuu | EventId::Nonupeipe | EventId::DollRoom | EventId::Tanx) { return None; }
        let index = event.options.iter().position(|o| o.option_id.legacy_id() == option_id)?;
        event.relics.get(index).copied()
    }

    /// Ranwid closes callbacks over these exact inventory instances on entry.
    pub fn observation_ranwid_offers(&self) -> Option<(Option<(usize,PotionId)>,Option<(usize,RelicId)>)> {
        let event=self.current_event.as_ref()?;
        if event.id!=EventId::RanwidTheElder || event.ints[2]!=0 {return None;}
        let potion=usize::try_from(event.ints[0]).ok().and_then(|slot|
            self.run_ctx().potions.get(slot).copied().flatten().map(|id|(slot,id)));
        let relic=usize::try_from(event.ints[1]).ok().and_then(|slot|
            self.run_ctx().relics.get(slot).filter(|r|Self::event_relic_is_tradable(r)).map(|r|(slot,r.id)));
        Some((potion,relic))
    }

    pub fn observation_nonupeipe_bracelet_allowed(&self)->bool {
        self.run_ctx().deck.iter().filter(|c|Self::event_can_enchant(c,"Swift")).count()>=4
    }

    pub fn observation_crystal_price(&self)->Option<i32> {
        self.current_event.as_ref().filter(|e|e.id==EventId::CrystalSphere && e.crystal.is_none())
            .map(|e|e.ints[0])
    }

    /// C# ColorfulPhilosophers closes each callback over the selected CardPool.
    /// Read the retained generated pool, never infer it from an ordinal or title.
    pub fn observation_philosopher_pool(&self, ordinal: usize) -> Option<crate::character::Character> {
        let event = self.current_event.as_ref()?;
        if event.id != EventId::ColorfulPhilosophers || ordinal >= event.ints[0] as usize { return None; }
        PHILOSOPHER_POOL_ORDER.get(*event.ints.get(ordinal + 1)? as usize).copied()
    }

    /// Public covered-cell coordinates only; item identities stay private.
    pub fn observation_sphere_hidden_cells(&self) -> Option<Vec<(usize, usize)>> {
        let event = self.current_event.as_ref()?;
        if event.id != EventId::CrystalSphere { return None; }
        Some(event.crystal.as_ref()?.hidden_cells())
    }

    pub fn observation_choir_price(&self) -> Option<i32> {
        let event = self.current_event.as_ref()?;
        (event.id == EventId::LuminousChoir).then_some(event.ints[0])
    }

    /// MerchantRelicEntry public model, Cost and IsStocked, in slot order.
    pub fn observation_fake_merchant_inventory(&self) -> Option<Vec<(RelicId, i32, bool)>> {
        let event = self.current_event.as_ref()?;
        if event.id != EventId::FakeMerchant { return None; }
        Some(event.relics.iter().enumerate().map(|(i, &id)|
            (id, event.ints[i], event.flags & (1 << i) == 0)).collect())
    }

    /// RelicTrader.GetRelicHoverTips displays both retained models, not labels.
    pub fn observation_relic_trader_offers(&self) -> Option<Vec<(RelicId, RelicId)>> {
        let event = self.current_event.as_ref()?;
        if event.id != EventId::RelicTrader { return None; }
        let count = self.run_ctx().relics.iter().filter(|r| Self::event_relic_is_tradable(r)).count().min(3);
        (0..count).map(|i| {
            let owned = self.run_ctx().relics.get(usize::try_from(event.ints[i]).ok()?)?;
            if !Self::event_relic_is_tradable(owned) { return None; }
            Some((owned.id, *event.relics.get(i)?))
        }).collect()
    }

    /// StoneOfAllTime retains the actual potion instance and locks inventory.
    pub fn observation_stone_offers(&self) -> Option<(Option<(usize, PotionId)>, bool)> {
        let event = self.current_event.as_ref()?;
        if event.id != EventId::StoneOfAllTime { return None; }
        let potion = usize::try_from(event.ints[0]).ok().and_then(|slot|
            self.run_ctx().potions.get(slot).copied().flatten().map(|id| (slot, id)));
        let can_push = self.run_ctx().deck.iter().any(|c| Self::event_can_enchant(c, "Vigorous"));
        Some((potion, can_push))
    }
    /// Last entered coordinate; SetActInternal clears it before map travel.
    pub fn observation_map_position(&self) -> Option<(i32, i32)> {
        self.acts.get(self.current_act)?.map.as_ref()?;
        self.run_ctx().coord
    }
    #[inline]
    fn is_multiplayer(&self) -> bool {
        self.player_count > 1
    }

    pub fn run_ctx(&self) -> &RunCtx {
        self.combat
            .as_ref()
            .map_or_else(|| self.run.as_ref().expect("run context"), |c| &c.run)
    }
    /// Read-only selector metadata for the observation encoder.
    pub(crate) fn observation_run_choice(&self) -> Option<RunCardChoice> {
        if let Some(choice)=&self.pending_run_choice { return Some(choice.clone()); }
        let choice=self.run_choice.as_ref()?;
        let options=choice.candidates.iter().filter_map(|&i| self.run_ctx().deck.get(i))
            .map(|card| RunChoiceCard {instance_id:card.instance_id,card_id:card.id,source_pile:"deck"}).collect();
        let (prompt,min,max,effect,single)=match choice.kind {
            RunDeckChoiceKind::Smith { .. } => ("Choose a card to upgrade",1,1,RunChoiceEffect::Upgrade,true),
            RunDeckChoiceKind::ShopRemove { .. } => ("Choose a card to remove",1,1,RunChoiceEffect::Remove {damage_after:0},true),
            RunDeckChoiceKind::Cook { .. } => ("Choose 2 cards to cook away",2,2,RunChoiceEffect::Remove {damage_after:0},false),
        };
        Some(RunCardChoice {wire_source:Some(match choice.kind {
            RunDeckChoiceKind::Smith { .. } => "rest:smith",
            RunDeckChoiceKind::ShopRemove { .. } => "shop:remove",
            RunDeckChoiceKind::Cook { .. } => "rest:cook",
        }),prompt,options,
            selected:choice.selected.iter().filter_map(|deck| choice.candidates.iter().position(|i| i==deck)).collect(),
            free_slots:Vec::new(),
            min_choices:min,max_choices:max,allow_skip:false,single_select:single,
            effect,resume:ChoiceResume::MapChoice,reward_cards:Vec::new()})
    }
    /// Read-only transplant inputs, retaining the exact selection toggle order.
    /// Unlike observation_progress_run_choice this never sorts selected indices.
    pub fn observation_ordered_run_choice(&self) -> Option<ObservationRunChoice> {
        let choice = self.observation_run_choice()?;
        Some(ObservationRunChoice {
            source: self.observation_selector_source(),
            prompt: choice.prompt,
            options: choice.options.iter().map(|card| ObservationChoiceCard {
                instance_id: card.instance_id, card_id: card.card_id,
                source_pile: card.source_pile,
            }).collect(),
            selected_in_order: choice.selected.clone(),
            min_choices: choice.min_choices, max_choices: choice.max_choices,
            allow_skip: choice.allow_skip, single_select: choice.single_select,
            is_multi: choice.is_multi(), can_confirm: choice.can_confirm(),
            operation: match choice.effect {
                RunChoiceEffect::AddCards => ObservationChoiceOperation::AddCards,
                RunChoiceEffect::Upgrade => ObservationChoiceOperation::Upgrade,
                RunChoiceEffect::Enchant { name, amount } => ObservationChoiceOperation::Enchant { name: name.name(), amount },
                _ => ObservationChoiceOperation::Unsupported,
            },
            generated_cards: choice.reward_cards,
        })
    }
    /// Unencoded run ownership/history facts needed by readonly binding hashes.
    pub fn observation_selector_ownership(&self) -> (&'static str, usize, Vec<Coord>, bool) {
        let visited = self.visible_map().map_or_else(Vec::new, |map| {
            self.visited_points.iter().map(|&i| map.points[i as usize].coord).collect()
        });
        (self.character.name(), self.player_count, visited, !self.out_of_combat_potions_locked())
    }
    /// Extra-reward classes not represented by the frozen r7 reward menu.
    pub(crate) fn observation_has_unencoded_extra_reward(&self) -> bool {
        self.reward.items.iter().any(|item| !item.consumed && matches!(
            item.kind, RewardItemKind::SpecialCard { .. } | RewardItemKind::CardRemoval { .. }))
    }
    /// Stable source keys for non-card reward kinds whose policy wire is gated.
    pub fn observation_extra_reward_sources(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        for item in self.reward.items.iter().filter(|item| !item.consumed) {
            let source = match item.kind {
                RewardItemKind::SpecialCard { .. } => Some("reward:SPECIAL_CARD"),
                RewardItemKind::CardRemoval { .. } => Some("reward:REMOVE_CARD"),
                _ => None,
            };
            if let Some(source) = source && !out.contains(&source) { out.push(source); }
        }
        out
    }
    /// Retained original reward cards; no generation or acquisition side effect.
    pub fn observation_special_card_rewards(&self) -> Vec<(Card, bool)> {
        let skip_allowed = self.reward.items.iter().any(|item| !item.consumed && item.skippable);
        self.ordered_remaining_reward_indices().into_iter().filter_map(|index| {
            match &self.reward.items[index].kind {
                RewardItemKind::SpecialCard { card, .. } => Some((card.clone(), skip_allowed)),
                _ => None,
            }
        }).collect()
    }
    /// Stocked shop cards with their inventory positions.
    pub fn observation_shop_card_offers(&self) -> Vec<(usize, Card)> {
        if self.phase != RunPhase::Shop { return Vec::new(); }
        self.shop.cards.iter().chain(self.shop.colorless_cards.iter()).enumerate()
            .filter_map(|(index, entry)| entry.card.as_ref().map(|card| (index, card.clone())))
            .collect()
    }

    /// Cards of the active ordinary reward, in the game's displayed order.
    pub fn observation_active_card_reward_cards(&self) -> &[Card] {
        let Some(active) = self.reward.active else { return &[] };
        match &self.reward.items[active].kind {
            RewardItemKind::Card { cards, .. } => cards.as_slice(),
            _ => &[],
        }
    }

    /// Ordered selector inputs for connected replay, including generated cards.
    pub fn observation_selector_cards(&self) -> Option<(Vec<Card>, usize, usize)> {
        let choice = self.observation_run_choice()?;
        let cards = choice.options.iter().map(|option| {
            choice.reward_cards.iter().chain(self.run_ctx().deck.iter())
                .find(|card| card.instance_id == option.instance_id && card.id == option.card_id)
                .expect("selector option must retain its source card").clone()
        }).collect();
        Some((cards, choice.min_choices, choice.max_choices))
    }
    /// Read-only diagnostic context for persistent and projected run selectors.
    pub fn observation_selector_context(&self) -> Option<String> {
        let choice = self.observation_run_choice()?;
        let source = choice.wire_source.unwrap_or("unrecorded");
        Some(format!("{source};effect={:?};prompt={};min={};max={}",
            choice.effect, choice.prompt, choice.min_choices, choice.max_choices))
    }
    /// Stable named selector site used by rule-level observation admission.
    pub fn observation_selector_source(&self) -> Option<&'static str> {
        let choice = self.observation_run_choice()?;
        // SelfHelpBook uses three different C# CanEnchant predicates. In
        // particular, equal Sharp/Swift sets cannot prove the Nimble set:
        // ExpectAFight is a known C#-only Nimble candidate. Keep the literal
        // whole-screen key unchanged, but never share rule-level evidence.
        if choice.wire_source == Some("event.self_help_book.enchant") {
            return match choice.effect {
                RunChoiceEffect::Enchant { name: EnchantmentId::Sharp, amount: 2 } =>
                    Some("event.self_help_book.sharp"),
                RunChoiceEffect::Enchant { name: EnchantmentId::Nimble, amount: 2 } =>
                    Some("event.self_help_book.nimble"),
                RunChoiceEffect::Enchant { name: EnchantmentId::Swift, amount: 2 } =>
                    Some("event.self_help_book.swift"),
                _ => None,
            };
        }
        choice.wire_source
    }
    /// Exact generated Neow offer, without resolving its pickup.
    pub fn native_neow_offers(&self) -> Option<[(super::EventOptionIdentity, RelicId); 3]> {
        (self.phase == RunPhase::Event && self.current_act == 0 && self.run_ctx().total_floor == 1 && self.current_event.is_none())
            .then(|| self.neow.map(|offer| (offer.option_id, offer.relic)))
    }

    pub fn native_event_page(&self) -> Option<super::EventPageIdentity> {
        self.current_event.as_ref().map(|event| event.options.page)
    }

    pub fn native_crystal_view(&self) -> Option<super::NativeCrystalView> {
        let event = self.current_event.as_ref()?;
        let mut view = event.crystal.as_ref()?.public_view();
        if let Some(option) = event.options.items.first() {
            if let super::EventParameter::Sphere { big, .. } = option.option_id.parameter {
                view.big_tool = big;
            }
        }
        Some(view)
    }

    pub fn native_event_options(&self) -> Option<&[super::NativeEventOption]> {
        self.current_event.as_ref().map(|event| &*event.options)
    }

    pub fn native_event_cards(&self) -> &[crate::tables::CardId] {
        self.current_event.as_ref().map_or(&[], |event| event.cards.as_slice())
    }

    /// Compatibility boundary for existing replay/observation consumers.
    pub fn observation_neow_relic(&self, option: &str) -> Option<RelicId> {
        self.neow.iter().find(|n| n.option_id.legacy_id() == option).map(|n| n.relic)
    }
    /// Offline candidate-set certificate only; never an admission override.
    /// The caller must supply the complete ordered instance IDs independently
    /// captured from the legacy selector, then separately prove every wire row.
    pub fn verify_self_help_nimble_candidate_set(&self, legacy: &[u32]) -> Option<Vec<usize>> {
        let choice = self.observation_run_choice()?;
        if choice.wire_source != Some("event.self_help_book.enchant")
            || !matches!(choice.effect, RunChoiceEffect::Enchant { name: EnchantmentId::Nimble, amount: 2 })
            || !choice.single_select || choice.min_choices != 1 || choice.max_choices != 1
            || choice.allow_skip || !choice.selected.is_empty() || !choice.reward_cards.is_empty()
            || choice.prompt != "Choose a card to enchant with Nimble" || legacy.is_empty()
        { return None; }
        // Audited C# SelfHelpBook.SelectAndEnchant restricts to Skill;
        // Nimble.CanEnchant delegates to base then requires GainsBlock.
        // ExpectAFight.cs explicitly overrides GainsBlock => true.
        let expected: Vec<_> = self.run_ctx().deck.iter()
            .filter(|c| c.card_type == CardType::Skill && Self::event_can_enchant(c, "Nimble"))
            .collect();
        if expected.len() != choice.options.len()
            || expected.iter().zip(&choice.options).any(|(card, option)|
                option.source_pile != "deck" || option.instance_id != card.instance_id
                    || option.card_id != card.id)
            || expected.iter().filter(|c| c.id == CardId::ExpectAFight).count() != 1
        { return None; }
        let legacy_expected: Vec<_> = expected.iter().enumerate()
            .filter(|(_, c)| c.id != CardId::ExpectAFight).collect();
        if legacy_expected.len() != legacy.len()
            || legacy_expected.iter().zip(legacy).any(|((_, card), id)| card.instance_id != *id)
            || legacy.iter().collect::<std::collections::BTreeSet<_>>().len() != legacy.len()
        { return None; }
        Some(legacy_expected.into_iter().map(|(index, _)| index).collect())
    }

    pub(crate) fn observation_selector_integrity(&self) -> bool {
        self.observation_run_choice().is_some_and(|c| {
            if c.selected.iter().any(|&i|i>=c.options.len()) {
                return false;
            }
            if c.reward_cards.is_empty() {
                c.options.iter().all(|o| self.run_ctx().deck.iter().any(|card|
                    card.instance_id==o.instance_id && card.id==o.card_id))
            } else {
                c.options.len()==c.reward_cards.len() && c.options.iter().zip(&c.reward_cards).all(|(o,card)|
                    o.instance_id==card.instance_id && o.card_id==card.id)
            }
        })
    }
    pub(crate) fn observation_verified_selector(&self) -> bool {
        self.observation_run_choice().is_some_and(|c|
            self.observation_selector_integrity() && self.recorded_selector_shape(&c))
    }
    /// Canonical recorder key; source identity never depends on source locations.
    pub fn observation_selector_shape(&self) -> Option<String> {
        self.observation_run_choice().map(|c| self.selector_shape_key(&c))
    }
    fn selector_shape_key(&self,c:&RunCardChoice) -> String {
        let source=c.wire_source.expect("selector constructor must name its source");
        assert!(!source.is_empty(), "selector source must not be empty");
        let kinds=c.options.iter().map(|o|o.source_pile).collect::<std::collections::BTreeSet<_>>()
            .into_iter().collect::<Vec<_>>().join(",");
        let ctx=self.run_ctx();
        // Exact ordered candidates, selected indices, prompt/purpose and phase,
        // plus all noncombat state-row inputs determining literal source routes.
        // Counts alone must never let a different C# option set borrow a proof.
        let mut key=format!("screen-v2;source={source};options={kinds};screen={:?}",
            (self.phase(),self.current_event_id(),self.public_act1_boss(),c,
                (ctx.hp,ctx.max_hp,ctx.gold,ctx.total_floor,ctx.ascension,ctx.act_index),
                &ctx.deck,&ctx.potions,&ctx.relics));
        // Inventory-augmented screens require a distinct witness of the
        // complete executable candidate order, not a Choose-only certificate.
        let mut copy=self.clone();
        let actions=copy.available_actions();
        if actions.iter().any(|a|matches!(a.kind,RunActionKind::UsePotion|RunActionKind::DiscardPotion)) {
            key.push_str(&format!(";inventory-candidates-v1={actions:?}"));
        }
        key
    }
    fn recorded_selector_shape(&self,c:&RunCardChoice) -> bool {
        if c.selected.iter().any(|&i|i>=c.options.len()) {return false;}
        recorded_selector_key(&self.selector_shape_key(c))
    }
    /// Read-only identity of a generated card offer, stable across modal closes.
    pub fn observation_reward_card_identity(&self, index: usize) -> Option<u64> {
        let item = *self.ordered_remaining_reward_indices().get(index)?;
        match &self.reward.items.get(item)?.kind {
            RewardItemKind::Card { cards, .. } => cards.first().map(|c| u64::from(c.instance_id)),
            _ => None,
        }
    }
    /// Presentation-independent remaining rewards and selected deck options.
    /// Frozen StructuredEnv._reward_semantic_key/_pending_choice_semantic_key.
    pub fn observation_progress_menu(&self) -> Vec<(&'static str, &'static str, &'static str, u32, u32)> {
        let mut rewards: Vec<_> = self.reward.items.iter().filter(|i| !i.consumed).map(|i| match &i.kind {
            RewardItemKind::Gold(amount) => ("GOLD", "", "", (*amount).max(0) as u32, 0),
            RewardItemKind::Potion(id) => ("POTION", id.name(), "", 0, 0),
            RewardItemKind::Relic(id) => ("RELIC", "", id.name(), 0, 0),
            RewardItemKind::Card { progress, .. } => ("CARD", "", "", progress.cards_picked, progress.rerolls_used),
            RewardItemKind::CardBundles { .. } => ("CARD_BUNDLE", "", "", 0, 0),
            RewardItemKind::SpecialCard { .. } => ("ADD_CARD", "", "", 0, 0),
            RewardItemKind::CardRemoval { .. } => ("REMOVE_CARD", "", "", 0, 0),
        }).collect();
        rewards.sort_unstable();
        rewards
    }
    /// All reward objects, including consumed ones, for counter auditing.
    /// Stable ordinary-card ordinal, including canceled but unconsumed rewards.
    pub fn observation_active_card_reward_ordinal(&self) -> Option<usize> {
        let active=self.reward.active?;
        Some(self.reward.items[..active].iter()
            .filter(|item|matches!(item.kind,RewardItemKind::Card{..})).count())
    }

    /// Skipping the active card reward consumes it and leaves no other reward to take: the
    /// original game's equivalent is cancelling its screen, then skipping the RewardsSet.
    /// Gold counts as taken, because the rewards screen claims it before any other input.
    pub fn observation_card_reward_skip_completes(&self) -> bool {
        let Some(active)=self.reward.active else { return false };
        self.reward.items.get(active).is_some_and(|item|item.skip_completes)
            && self.reward.items.iter().enumerate().all(|(index,item)|index==active || item.consumed
                || matches!(item.kind,RewardItemKind::Gold(_)))
    }

    /// Stable PotionReward ordinal in the retained original RewardsSet.
    pub fn observation_potion_reward_ordinal(&self, remaining_index:Option<usize>) -> Option<usize> {
        let selected=match remaining_index {
            Some(index)=>*self.ordered_remaining_reward_indices().get(index)?,
            None=>self.reward.active?,
        };
        if !matches!(self.reward.items.get(selected)?.kind,RewardItemKind::Potion(_)) {return None;}
        Some(self.reward.items[..selected].iter()
            .filter(|item|matches!(item.kind,RewardItemKind::Potion(_))).count())
    }

    pub fn observation_card_reward_counters(&self) -> Vec<(u32,u32)> {
        self.reward.items.iter().filter_map(|item| match &item.kind {
            RewardItemKind::Card { progress, .. } => Some((progress.cards_picked,progress.rerolls_used)),
            _ => None,
        }).collect()
    }
    /// Full source-card snapshots, not only model IDs; reads no RNG.
    pub fn observation_progress_run_choice(&self) -> Result<Option<(Vec<usize>,Vec<(&'static str,Card)>)>, &'static str> {
        let (mut selected, options) = if let Some(c) = &self.pending_run_choice {
            let mut cards=Vec::new();
            for option in &c.options {
                let card=c.reward_cards.iter().chain(self.run_ctx().deck.iter())
                    .find(|card| card.instance_id == option.instance_id)
                    .ok_or("progress choice option card is missing")?;
                cards.push((option.source_pile,card.clone()));
            }
            (c.selected.clone(),cards)
        } else if let Some(c) = &self.run_choice {
            let mut cards=Vec::new();
            for &index in &c.candidates {
                cards.push(("deck",self.run_ctx().deck.get(index)
                    .ok_or("progress deck choice index is missing")?.clone()));
            }
            (c.selected.clone(),cards)
        } else { return Ok(None) };
        selected.sort_unstable();
        Ok(Some((selected,options)))
    }
    /// EventState has no independent pending-choice owner in this engine:
    /// event grids are registered in pending_run_choice, as in r7 run_state.
    pub fn observation_progress_event_choice(&self) -> Option<(Vec<usize>,Vec<(&'static str,Card)>)> {
        None
    }
    /// The Architect's Proceed calls the original game's WinRun explicitly.
    pub fn observation_full_run_victory(&self) -> bool {
        self.phase == RunPhase::RunOver && self.full_run_victory && self.unported.is_none()
    }

    /// Architect can only finish a run after a won final-boss combat.
    pub fn observation_final_boss_defeated(&self) -> bool {
        self.phase == RunPhase::Event && self.current_event_id() == Some("THE_ARCHITECT")
            && self.combat.as_ref().is_some_and(|c| c.is_over && c.won && c.run.room_type == RoomType::Boss)
            && self.current_act + 1 == self.acts.len() && self.unported.is_none()
    }
    #[inline]
    fn run_ctx_mut(&mut self) -> &mut RunCtx {
        if let Some(c) = self.combat.as_mut() {
            &mut c.run
        } else {
            self.run.as_mut().expect("run context")
        }
    }
    /// Test support for crates that replay recorded runs: stages run state (a relic) that no
    /// available capture reaches. Gameplay never calls it.
    #[doc(hidden)]
    pub fn run_ctx_mut_for_tests(&mut self) -> &mut RunCtx { self.run_ctx_mut() }

    pub fn available_actions(&mut self) -> Vec<RunAction> {
        if self.phase==RunPhase::Shop&&self.pending_run_choice.is_none()&&self.parasol_next_relic.is_some() {
            if let Err(reason)=self.auto_purchase_shop_inventory(){self.unported=Some(reason);}
        }
        let mut out = Vec::new();
        // sim_r1_events: run-level card choices pre-empt every non-combat phase.
        if self.phase != RunPhase::Combat && self.pending_run_choice.is_some() {
            self.pending_run_choice_actions(&mut out);
            return out;
        }
        match self.phase {
            RunPhase::Event if self.current_act == 0 && self.run_ctx().total_floor == 1 => {
                for choice in self.neow {
                    let mut a = RunAction::new(RunActionKind::EventChoice);
                    a.option_id = Some(choice.option_id.legacy_id());
                    a.event_option_id = Some(choice.option_id);
                    a.label = Some(neow_label(choice.relic));
                    a.description = Some(if choice.option_id.offer_index(EventOptionId::NeowPageNameRelicIdEntry) == Some(2) {
                        "Gain a cursed relic"
                    } else {
                        "Gain a positive relic"
                    });
                    out.push(a);
                }
            }
            RunPhase::MapChoice => {
                self.out_of_combat_potion_actions(&mut out);
                let map = self.acts[self.current_act].map.as_ref().unwrap();
                // run: run/run_state.py:1948
                if self.visited_points.is_empty() {
                    let p = &map.points[map.start as usize];
                    push_move_action(&mut out, p.coord, p.point_type);
                } else if self.winged_boots_free_travel() {
                    let next_row = map.points[self.current_point as usize].coord.row + 1;
                    for col in 0..super::map::MAP_WIDTH {
                        // C# MapTravel: removed points are not destinations.
                        if let Some(p) = map.point(Coord::new(col, next_row)) {
                            push_move_action(&mut out, p.coord, p.point_type);
                        }
                    }
                } else {
                    for &child in &map.points[self.current_point as usize].children {
                        let p = &map.points[child as usize];
                        push_move_action(&mut out, p.coord, p.point_type);
                    }
                }
            }
            RunPhase::Combat => self.combat_actions(&mut out),
            RunPhase::CardReward => {
                self.reward_actions(&mut out);
                if !self.replay_reward_is_nested() {
                    self.out_of_combat_potion_actions(&mut out);
                }
            }
            RunPhase::Treasure if !self.options.legacy_reward_modals && !self.treasure_opened => {
                // NTreasureRoom: the chest is the room's only button until OpenChest; the
                // proceed stays disabled until the chest has been opened (NTreasureRoom.cs:203-207,
                // 219-245, 282-293). The frozen r7 wire keeps the atomic Collect below.
                let mut open = RunAction::new(RunActionKind::OpenReward);
                open.relic_id = self.treasure_relic;
                out.push(open);
                self.out_of_combat_potion_actions(&mut out);
            }
            RunPhase::Treasure if !self.options.legacy_reward_modals && self.treasure_relic.is_none() => {
                // RelicPickingFinished: the Proceed is the room's button (NTreasureRoom.cs:249-255).
                out.push(RunAction::new(RunActionKind::SkipRewards));
                self.out_of_combat_potion_actions(&mut out);
            }
            RunPhase::Treasure => {
                let mut a = RunAction::new(RunActionKind::Collect);
                a.relic_id = self.treasure_relic;
                out.push(a);
                // NTreasureRoom.OpenChest enables the solo proceed as a Skip once the
                // chest is open (NTreasureRoom.cs:240-244). The frozen r7 wire has no Skip
                // candidate (only the atomic Collect), so its lanes are not offered one.
                if let Some(relic) = self.treasure_relic.filter(|_| !self.options.legacy_reward_modals) {
                    let mut skip = RunAction::new(RunActionKind::SkipRelic);
                    skip.relic_id = Some(relic);
                    out.push(skip);
                }
                self.out_of_combat_potion_actions(&mut out);
            }
            RunPhase::Shop => {
                if self.run_choice.is_some() {
                    self.run_choice_actions(&mut out);
                    self.out_of_combat_potion_actions(&mut out);
                } else {
                    self.shop_actions(&mut out);
                    self.foul_potion_shop_actions(&mut out);
                }
            }
            RunPhase::RestSite => {
                if self.run_choice.is_some() {
                    self.run_choice_actions(&mut out);
                } else {
                    self.rest_actions(&mut out);
                }
                self.out_of_combat_potion_actions(&mut out);
            }
            RunPhase::RunOver => {}
            RunPhase::Event => {
                if let Some(event) = self.current_event.as_ref() {
                    for option in &event.options {
                        // Locked buttons are visible UI, not legal actions.
                        if !option.enabled { continue; }
                        let mut action = RunAction::new(RunActionKind::EventChoice);
                        action.option_id = Some(option.option_id.legacy_id());
                        action.event_option_id = Some(option.option_id);
                        action.label = Some(option.label);
                        action.description = if option.dynamic_description.is_some() {
                            None
                        } else {
                            Some(option.description)
                        };
                        action.dynamic_description = option.dynamic_description;
                        action.enabled = option.enabled;
                        if event.id == EventId::FakeMerchant {
                            if let Some(index) = event.options.iter().position(|o| o.option_id == option.option_id)
                                .filter(|&i| i < event.relics.len()) {
                                action.price = Some(event.ints[index]);
                                action.relic_id = Some(event.relics[index]);
                            }
                        }
                        if (option.option_id.is(EventOptionId::LuminousChoirInitialOfferTribute) && option.enabled)
                            || option.option_id.is(EventOptionId::WhisperingHollowInitialGold)
                            || option.option_id.is(EventOptionId::CrystalSphereInitialUncoverFuture) {
                            action.price = Some(event.ints[0]);
                        }
                        out.push(action);
                    }
                    self.out_of_combat_potion_actions(&mut out);
                    if event.id == EventId::FakeMerchant { self.foul_potion_shop_actions(&mut out); }
                }
            }
        }
        out
    }

    fn out_of_combat_potion_actions(&self, out: &mut Vec<RunAction>) {
        if self.pending_run_choice.is_some() || self.run_choice.is_some() || self.out_of_combat_potions_locked() { return; }
        for (slot, p) in self.run_ctx().potions.iter().copied().enumerate() {
            let Some(id) = p else { continue };
            let info = &POTION_INFO[id.index()];
            if info.usage == PotionUsageType::AnyTime && id != PotionId::Foulpotion {
                let mut a = RunAction::new(RunActionKind::UsePotion);
                a.slot_index = Some(slot);
                a.potion_id = Some(id);
                if info.target == PotionTargetType::AnyPlayer {
                    a.target_player_id = Some(PLAYER_ID);
                }
                out.push(a);
            }
            let mut a = RunAction::new(RunActionKind::DiscardPotion);
            a.slot_index = Some(slot);
            a.potion_id = Some(id);
            out.push(a);
        }
    }

    fn combat_actions(&mut self, out: &mut Vec<RunAction>) {
        let Some(c) = self.combat.as_mut() else {
            return;
        };
        if c.is_over {
            return;
        }
        if let Some(choice) = c.pending_choice.as_ref() {
            if choice.is_multi() {
                let count = c.choice_selected.len() as u16;
                if count >= choice.min || (choice.allow_skip && count == 0) {
                    out.push(RunAction::new(RunActionKind::ConfirmChoice));
                }
            } else if choice.allow_skip {
                out.push(RunAction::new(RunActionKind::ConfirmChoice));
            }
            for (i, &k) in c.choice_options.iter().enumerate() {
                let selected = c.choice_selected.contains(&(i as u16));
                if !selected && choice.is_multi() && c.choice_selected.len() as u16 >= choice.max {
                    continue;
                }
                let card = &c.cards[k as usize];
                let mut a = RunAction::new(RunActionKind::Choose);
                a.index = Some(i);
                a.card_id = Some(card.id);
                a.cost = Some(card.cost);
                a.selected = Some(selected);
                a.source_pile = Some(match choice.source {
                    crate::combat::PileKind::Hand => "hand",
                    crate::combat::PileKind::Draw => "draw",
                    crate::combat::PileKind::Discard => "discard",
                    crate::combat::PileKind::Exhaust => "exhaust",
                    crate::combat::PileKind::Play => "play",
                    crate::combat::PileKind::None => "none",
                });
                out.push(a);
            }
            return;
        }
        out.push(RunAction::new(RunActionKind::EndTurn));
        for (slot, p) in c.run.potions.iter().copied().enumerate() {
            let Some(id) = p else { continue };
            if c.can_discard_potion_for_player(0, slot) {
                let mut a = RunAction::new(RunActionKind::DiscardPotion);
                a.player_id = Some(PLAYER_ID);
                a.slot_index = Some(slot);
                a.potion_id = Some(id);
                out.push(a);
            }
            let info = &POTION_INFO[id.index()];
            if info.target == PotionTargetType::AnyEnemy {
                for (i, &enemy) in c.enemies.iter().enumerate() {
                    if c.cr(enemy).is_alive() && c.can_use_potion(slot, Some(i)) {
                        let mut a = RunAction::new(RunActionKind::UsePotion);
                        a.player_id = Some(PLAYER_ID);
                        a.slot_index = Some(slot);
                        a.potion_id = Some(id);
                        a.target_index = Some(i);
                        a.target_name = Some(c.cr(enemy).monster_id);
                        out.push(a);
                    }
                }
            } else if c.can_use_potion(slot, None) {
                let mut a = RunAction::new(RunActionKind::UsePotion);
                a.player_id = Some(PLAYER_ID);
                a.slot_index = Some(slot);
                a.potion_id = Some(id);
                out.push(a);
            }
        }
        for i in 0..c.players[crate::combat::PLAYER].hand.len() {
            let k = c.players[crate::combat::PLAYER].hand[i];
            if !c.can_play_card(k) {
                continue;
            }
            let card = &c.cards[k as usize];
            let (card_id, cost, target) = (card.id, card.cost, c.card_target_type(k));
            if target == TargetType::AnyEnemy {
                for (j, &enemy) in c.enemies.iter().enumerate() {
                    if !c.cr(enemy).is_alive() {
                        continue;
                    }
                    let mut a = RunAction::new(RunActionKind::PlayCard);
                    a.player_id = Some(PLAYER_ID);
                    a.hand_index = Some(i);
                    a.card_id = Some(card_id);
                    a.cost = Some(cost);
                    a.target_index = Some(j);
                    a.target_name = Some(c.cr(enemy).monster_id);
                    out.push(a);
                }
            } else {
                let mut a = RunAction::new(RunActionKind::PlayCard);
                a.player_id = Some(PLAYER_ID);
                a.hand_index = Some(i);
                a.card_id = Some(card_id);
                a.cost = Some(cost);
                out.push(a);
            }
        }
    }

    fn can_procure_potion(&self) -> bool {
        let run = self.run_ctx();
        run.potions.iter().filter(|p| p.is_some()).count() < run.max_potion_slots as usize
    }

    /// Apply the selected Neow relic and its run-layer pickup effect. Relic pickup effects that
    /// need a reward/choice flow not implemented here remain explicitly fail-closed.
    pub fn apply_recorded_neow_outcome_for_parity(
        &mut self,
        option_id: &str,
    ) -> Result<(), &'static str> {
        let option = self.neow.iter().find(|choice| choice.option_id.legacy_id() == option_id)
            .map(|choice| choice.option_id).ok_or("unknown Neow option")?;
        self.resolve_neow_choice(option)
    }

    fn resolve_neow_choice(&mut self, option_id: EventOptionIdentity) -> Result<(), &'static str> {
        if self.phase != RunPhase::Event || self.run_ctx().total_floor != 1 {
            return Err("not at Neow");
        }
        let choice = self
            .neow
            .iter()
            .find(|x| x.option_id == option_id)
            .copied()
            .ok_or("unknown Neow option")?;
        // The startup marker describes the unresolved choice, not a failed pickup.
        // Clear it before invoking hooks so only an actual hook failure stops the chain.
        self.unported = None;
        self.remove_relic_from_bags(choice.relic)?;
        let mut relic = Relic::new(choice.relic);
        // C# RelicCmd.Obtain assigns RunState.TotalFloor before AfterObtained.
        relic.floor_added_to_deck = self.run_ctx().total_floor;
        self.run_ctx_mut().relics.push(relic);
        self.apply_neow_pickup(choice.relic)
    }

    fn apply_neow_pickup(&mut self, relic: RelicId) -> Result<(), &'static str> {
        match relic {
            // relics/shop_event.py:892-927 — one uniform, non-upgraded rare
            // Ironclad card, selected from the run's Rewards stream.
            RelicId::ArcaneScroll => {
                // C# ArcaneScroll.AfterObtained uses the owner's unlocked pool.
                let candidates: Vec<CardId> = super::card_pools::cards(self.character.into(), self.is_multiplayer())?
                    .into_iter()
                    .filter(|id| {
                        Card::from_factory(*id, false, 0)
                            .is_some_and(|card| card.rarity == CardRarity::Rare)
                    })
                    .collect();
                if !candidates.is_empty() {
                    let id = {
                        let run = self.run_ctx_mut();
                        candidates[run.rngs.rewards.choice_index(candidates.len())]
                    };
                    self.add_card_to_deck(id)?;
                }
            }
            // relics/ancient_new.py:102-108
            RelicId::DowsingRod => {
                self.add_card_to_deck(CardId::from_name("DOWSING").ok_or("Dowsing card missing")?)?
            }
            // relics/ancient_new.py:258-264
            RelicId::NeowsSacrifice => {
                let run = self.run_ctx_mut();
                if run.potions.len() < run.max_potion_slots as usize {
                    run.potions.push(Some(PotionId::Ambergris));
                }
                self.add_card_to_deck(CardId::Guilty)?;
            }
            // relics/ancient_new.py:270-276
            RelicId::NeowsTalisman => {
                let (strike, defend) = {
                    let deck = &self.run_ctx().deck;
                    let strike = deck.iter().rposition(|card| {
                        card.rarity == CardRarity::Basic && card.has_tag(CardTag::Strike)
                    });
                    let defend = deck.iter().rposition(|card| {
                        card.rarity == CardRarity::Basic && card.has_tag(CardTag::Defend)
                    });
                    (strike, defend)
                };
                for index in [strike, defend].into_iter().flatten() {
                    self.run_ctx_mut().upgrade_deck_card(index);
                }
            }
            // LeadPaperweight.cs AfterObtained awaits a skippable
            // FromChooseACardScreen, not a CardReward in a RewardsSet.
            RelicId::LeadPaperweight => {
                self.offer_lead_paperweight_choice(2)?;
                self.unported = None;
                return Ok(());
            }
            // PhialHolster.AfterObtained calls the two-potion factory once:
            // owner's epoch + shared source order, sampling without replacement.
            // Both draws happen before either TryToProcure, even with a full belt.
            RelicId::PhialHolster => {
                self.run_ctx_mut().max_potion_slots += 1;
                let mut pool=super::potion_pools::cards(self.character)
                    .ok_or("Phial Holster owner potion pool missing")?;
                let mut potions=Vec::new();
                for _ in 0..2 {
                    let rarity=shop::roll_potion_rarity(&mut self.run_ctx_mut().rngs.non_combat_generation);
                    let candidates:Vec<_>=pool.iter().enumerate()
                        .filter_map(|(index,id)|(POTION_INFO[id.index()].rarity==rarity).then_some(index)).collect();
                    let pick=self.run_ctx_mut().rngs.non_combat_generation.choice_index(candidates.len());
                    potions.push(pool.remove(candidates[pick]));
                }
                for potion in potions {
                    let _ = shop::procure_potion(self.run_ctx_mut(), potion);
                }
            }
            // relics/shop_event.py:2856-2868.
            RelicId::PreciseScissors => {
                let candidates = self.removable_deck_indices();
                if !candidates.is_empty() {
                    self.begin_run_card_choice(
                        "relic:PRECISE_SCISSORS",
                        "Choose a card to remove",
                        &candidates,
                        1,
                        1,
                        false,
                        RunChoiceEffect::Remove { damage_after: 0 },
                        ChoiceResume::MapChoice,
                    );
                    self.unported = None;
                    return Ok(());
                }
            }
            // relics/shop_event.py:2810-2824.
            RelicId::Pomander => {
                let candidates = self.upgradable_deck_indices();
                if !candidates.is_empty() {
                    self.begin_run_card_choice(
                        "relic:POMANDER",
                        "Choose a card to upgrade",
                        &candidates,
                        1,
                        1,
                        false,
                        RunChoiceEffect::Upgrade,
                        ChoiceResume::MapChoice,
                    );
                    self.unported = None;
                    return Ok(());
                }
            }
            // relics/shop_event.py:2828-2852.
            RelicId::PrecariousShears => {
                let candidates = self.removable_deck_indices();
                let count = 2.min(candidates.len());
                if count > 0 {
                    self.begin_run_card_choice(
                        "relic:PRECARIOUS_SHEARS",
                        "Choose 2 cards to remove",
                        &candidates,
                        count,
                        count,
                        false,
                        RunChoiceEffect::Remove { damage_after: 16 },
                        ChoiceResume::MapChoice,
                    );
                    self.unported = None;
                    return Ok(());
                }
                self.apply_event_effect(EventEffect::LoseHp(16))?;
                if self.run_ctx().hp == 0 {
                    self.unported = None;
                    return Ok(());
                }
            }
            // relics/ancient_new.py:21-55. Three uniform rare cards, no upgrade
            // roll; resolving or skipping the reward adds Injury afterwards.
            RelicId::HeftyTablet => {
                self.reward = RewardState::default();
                let item =
                    self.make_uniform_card_reward(3, self.character.into(), CardRarity::Rare, true, true)?;
                self.reward.items.push(item);
                self.reward.active = Some(0);
                self.phase = RunPhase::CardReward;
                self.unported = None;
                return Ok(());
            }
            // relics/shop_event.py:2265-2274.
            RelicId::LostCoffer => {
                self.reward = RewardState::default();
                let card =
                    self.make_noncombat_card_reward(3, self.character.into(), None, true, false, false)?;
                self.reward.items.push(card);
                let potion = self.roll_potion().ok_or("unsupported potion reward pool")?;
                self.reward.items.push(RewardItem {
                    kind: RewardItemKind::Potion(potion),
                    consumed: false,
                    skippable: true,
                    skip_completes: true,
                    add_injury_after: false,
                    neows_bones_final: false,
                });
                self.reward.active = Some(0);
                self.phase = RunPhase::CardReward;
                self.unported = None;
                return Ok(());
            }
            // relics/shop_event.py:3243-3250.
            RelicId::SmallCapsule => {
                self.reward = RewardState::default();
                let relic = self.pull_player_relic(None, false);
                self.reward.items.push(RewardItem {
                    kind: RewardItemKind::Relic(relic),
                    consumed: false,
                    skippable: true,
                    skip_completes: true,
                    add_injury_after: false,
                    neows_bones_final: false,
                });
                self.reward.active = Some(0);
                self.phase = RunPhase::CardReward;
                self.unported = None;
                return Ok(());
            }
            // relics/shop_event.py:3060-3083; run_state.py:1280-1313.
            RelicId::ScrollBoxes => {
                self.offer_neow_card_bundles()?;
                self.unported = None;
                return Ok(());
            }
            // relics/shop_event.py:2157-2167.
            RelicId::LargeCapsule => {
                // LargeCapsule.GetStrikeForCharacter/GetDefendForCharacter:
                // first Basic bearing each tag in Owner.Character.CardPool.
                let pool = super::card_pools::cards(self.character.into(), self.is_multiplayer())?;
                let basic = |tag| pool.iter().copied().find(|&id|
                    Card::from_factory(id, false, 0).is_some_and(|c|
                        c.rarity == CardRarity::Basic && c.has_tag(tag)));
                let strike = basic(CardTag::Strike).ok_or("LargeCapsule owner Strike missing")?;
                let defend = basic(CardTag::Defend).ok_or("LargeCapsule owner Defend missing")?;
                for _ in 0..2 {
                    let id = self.pull_player_relic(None, false);
                    self.obtain_event_relic(id)?;
                    if self.unported.is_some() {
                        return Ok(());
                    }
                }
                self.add_card_to_deck(strike)?;
                self.add_card_to_deck(defend)?;
            }
            // relics/shop_event.py:2219-2233.
            RelicId::LeafyPoultice => {
                {
                    let run = self.run_ctx_mut();
                    run.max_hp = (run.max_hp - 12).max(1);
                    run.hp = run.hp.min(run.max_hp);
                }
                let basics: Vec<u32> = self
                    .run_ctx()
                    .deck
                    .iter()
                    .filter(|card| card.rarity == CardRarity::Basic)
                    .filter(|card| !card.has_kw(KW_ETERNAL))
                    .filter(|card| card.has_tag(CardTag::Strike) || card.has_tag(CardTag::Defend))
                    .map(|card| card.instance_id)
                    .collect();
                let strike = self
                    .run_ctx()
                    .deck
                    .iter()
                    .find(|card| {
                        basics.contains(&card.instance_id) && card.has_tag(CardTag::Strike)
                    })
                    .map(|card| card.instance_id);
                let defend = self
                    .run_ctx()
                    .deck
                    .iter()
                    .find(|card| {
                        basics.contains(&card.instance_id) && card.has_tag(CardTag::Defend)
                    })
                    .map(|card| card.instance_id);
                for instance_id in [strike, defend].into_iter().flatten() {
                    self.transform_deck_card(instance_id)?;
                }
            }
            // relics/shop_event.py:2420-2431 — New Leaf offers a non-skippable
            // transform choice over the deck's transformable instances.
            RelicId::NewLeaf => {
                let candidates = self.transformable_deck_indices();
                if !candidates.is_empty() {
                    self.begin_run_card_choice(
                        "relic:NEW_LEAF",
                        "Choose a card to transform",
                        &candidates,
                        1,
                        1,
                        false,
                        RunChoiceEffect::Transform,
                        ChoiceResume::MapChoice,
                    );
                    self.unported = None;
                    return Ok(());
                }
            }
            // relics/ancient_new.py:300-315
            RelicId::SilkenTress => self.run_ctx_mut().gold = 0,
            // relics/shop_event.py:1387-1394
            RelicId::CursedPearl => {
                self.add_card_to_deck(CardId::from_name("GREED").ok_or("Greed card missing")?)?;
                treasure::gain_gold(self.run_ctx_mut(), 333);
            }
            // relics/shop_event.py:2048-2056
            RelicId::GoldenPearl => { treasure::gain_gold(self.run_ctx_mut(), 150); }
            // relics/shop_event.py:2408-2415
            RelicId::NeowsTorment => self.add_card_to_deck(
                CardId::from_name("NEOWS_FURY").ok_or("NeowsFury card missing")?,
            )?,
            // relics/shop_event.py:2436-2444
            RelicId::NutritiousOyster => {
                let run = self.run_ctx_mut();
                run.max_hp += 11;
                run.hp = (run.hp + 11).min(run.max_hp);
            }
            // These have no after_obtained effect in the frozen r7 source. Their ongoing relic
            // behaviour belongs to the relic packet and is not simulated by this pickup hook.
            RelicId::BoomingConch
            | RelicId::FishingRod
            | RelicId::LavaRock
            | RelicId::SilverCrucible
            | RelicId::StoneHumidifier
            | RelicId::WingedBoots => {}
            // Nested cross-character rewards and recursive ancient-relic rewards still need
            // dedicated queue semantics. Keep these source-grounded and fail closed.
            RelicId::Kaleidoscope => {
                return self.offer_kaleidoscope();
            }
            RelicId::NeowsBones => {
                return self.offer_neows_bones();
            }
            _ => {
                self.unported = Some("NEOW:unexpected pickup hook");
                return Ok(());
            }
        }

        self.unported = None;
        self.phase = RunPhase::MapChoice;
        Ok(())
    }

    pub fn take_action(&mut self, action: RunAction) -> Result<(), &'static str> {
        // RunManager.cs (0.113.0) ends a run at most once; the ended run accepts
        // no further decisions, including inventory-only potion actions.
        if self.phase == RunPhase::RunOver { return Err("run is over"); }
        if self.replay_reward_is_nested()
            && matches!(action.kind, RunActionKind::UsePotion | RunActionKind::DiscardPotion)
        {
            return Err("nested reward choice must be resolved first");
        }
        self.native_decision_started = true;
        if matches!(self.native_event_id(), Some(EventId::StoneOfAllTime | EventId::RanwidTheElder))
            && matches!(action.kind, RunActionKind::UsePotion | RunActionKind::DiscardPotion)
        {
            return Err("event locks potion use and removal");
        }
        // docs/mp_run_layer.md: this manager owns only seat zero's persistent
        // deck/inventory. RunAction.player_id uses network IDs (seat zero = 1).
        // Reject nonlocal acquisition and its continuations BEFORE mutating the
        // solo run, regardless of which relic an event/reward eventually picks.
        // In particular PrecariousShears, PaelsGrowth, Whetstone, PandorasBox,
        // NeowsTalisman and PotionBelt must never act on seat zero for a teammate.
        if (self.phase != RunPhase::Combat || action.kind == RunActionKind::DiscardPotion)
            && action.player_id.is_some_and(|id| id != PLAYER_ID)
        {
            self.unported = Some("owner pickup needs MP run layer");
            return Err("owner pickup needs MP run layer");
        }
        // sim_r1_events: same precedence as r7 RunManager.take_action.
        if self.phase != RunPhase::Combat && self.pending_run_choice.is_some() {
            return match action.kind {
                RunActionKind::Choose => {
                    self.resolve_run_choice(action.index.ok_or("missing choice index")?)
                }
                RunActionKind::ConfirmChoice => self.confirm_pending_run_choice(),
                RunActionKind::PickCard if self.pending_run_choice.as_ref()
                    .is_some_and(|c| c.single_select && !c.reward_cards.is_empty()) =>
                    self.resolve_run_choice(action.index.ok_or("missing card index")?),
                _ => Err("pending run choice must be resolved first"),
            };
        }
        match action.kind {
            RunActionKind::EventChoice => {
                let typed_option = if let Some(option) = action.event_option_id {
                    option
                } else if self.current_act == 0
                    && self.run_ctx().total_floor == 1
                    && self.current_event.is_none()
                {
                    let wire = action.option_id.ok_or("missing event option")?;
                    self.neow.iter().find(|choice| choice.option_id.legacy_id() == wire)
                        .map(|choice| choice.option_id).ok_or("invalid Neow option")?
                } else {
                    let wire = action.option_id.ok_or("missing event option")?;
                    self.current_event.as_ref().and_then(|event| event.options.iter()
                        .find(|option| option.option_id.legacy_id() == wire).map(|option| option.option_id))
                        .ok_or("invalid event option")?
                };
                if self.current_act == 0
                    && self.run_ctx().total_floor == 1
                    && self.current_event.is_none()
                {
                    return self.resolve_neow_choice(typed_option);
                }
                self.take_event_choice(typed_option)
            }
            RunActionKind::DiscardPotion => {
                let slot = action.slot_index.ok_or("missing potion slot")?;
                let run = self.run_ctx_mut();
                let id = run
                    .potions
                    .get(slot)
                    .copied()
                    .flatten()
                    .ok_or("invalid potion slot")?;
                if action.potion_id != Some(id) {
                    return Err("potion id mismatch");
                }
                run.potions[slot] = None;
                Ok(())
            }
            RunActionKind::UsePotion if self.phase != RunPhase::Combat => {
                self.use_potion_out_of_combat(action)
            }
            RunActionKind::Move => self.move_to(action.coord.ok_or("missing coord")?),
            RunActionKind::LeaveShop if self.phase == RunPhase::Shop => {
                self.run_choice = None;
                self.phase = RunPhase::MapChoice;
                Ok(())
            }
            RunActionKind::BuyCard if self.phase == RunPhase::Shop => {
                self.buy_shop_card(action.index.ok_or("missing shop card index")?)
            }
            RunActionKind::BuyRelic if self.phase == RunPhase::Shop => {
                self.buy_shop_relic(action.index.ok_or("missing shop relic index")?)
            }
            RunActionKind::BuyPotion if self.phase == RunPhase::Shop => {
                self.buy_shop_potion(action.index.ok_or("missing shop potion index")?)
            }
            RunActionKind::RemoveCard if self.phase == RunPhase::Shop => self.begin_shop_removal(),
            RunActionKind::RestOption if self.phase == RunPhase::RestSite => {
                let kind = if let Some(kind) = action.rest_option {
                    kind
                } else {
                    let wire = action.option_id.ok_or("missing rest option id")?;
                    self.rest.options.iter().find(|option| option.kind.legacy_id() == wire)
                        .map(|option| option.kind).ok_or("rest option unavailable")?
                };
                self.take_rest_option(kind)
            }
            RunActionKind::Choose if matches!(self.phase, RunPhase::Shop | RunPhase::RestSite) => {
                self.take_run_choice(action.index.ok_or("missing choice index")?)
            }
            RunActionKind::ConfirmChoice if self.phase == RunPhase::RestSite => {
                self.confirm_run_choice()
            }
            RunActionKind::EndTurn if self.phase == RunPhase::Combat => {
                self.combat.as_mut().ok_or("no combat")?.end_player_turn();
                self.after_combat_action()
            }
            RunActionKind::PlayCard if self.phase == RunPhase::Combat => {
                let ok = self.combat.as_mut().ok_or("no combat")?.play_card(
                    crate::combat::PLAYER,
                    action.hand_index.ok_or("missing hand index")?,
                    action.target_index,
                );
                if !ok {
                    return Err("play_card refused");
                }
                self.after_combat_action()
            }
            RunActionKind::UsePotion if self.phase == RunPhase::Combat => {
                let ok = self.combat.as_mut().ok_or("no combat")?.use_potion(
                    action.slot_index.ok_or("missing potion slot")?,
                    action.target_index,
                );
                if !ok {
                    return Err("use_potion refused");
                }
                self.after_combat_action()
            }
            RunActionKind::Choose if self.phase == RunPhase::Combat => {
                let ok = self
                    .combat
                    .as_mut()
                    .ok_or("no combat")?
                    .resolve_pending_choice(action.index);
                if !ok {
                    return Err("choice refused");
                }
                self.after_combat_action()
            }
            RunActionKind::ConfirmChoice if self.phase == RunPhase::Combat => {
                let ok = self
                    .combat
                    .as_mut()
                    .ok_or("no combat")?
                    .resolve_pending_choice(None);
                if !ok {
                    return Err("confirm refused");
                }
                self.after_combat_action()
            }
            RunActionKind::PickCard if self.phase == RunPhase::CardReward => {
                self.pick_card(action.index.ok_or("missing card index")?)
            }
            RunActionKind::RerollCardReward if self.phase == RunPhase::CardReward => {
                self.reroll_card_reward()
            }
            RunActionKind::SacrificeCardReward if self.phase == RunPhase::CardReward => {
                self.sacrifice_card_reward()
            }
            RunActionKind::PickCardBundle if self.phase == RunPhase::CardReward => {
                self.pick_card_bundle(action.index.ok_or("missing bundle index")?)
            }
            RunActionKind::Skip if self.phase == RunPhase::CardReward => self.skip_card_reward(),
            RunActionKind::SkipRewards if self.phase == RunPhase::CardReward => {
                self.skip_reward_set()
            }
            RunActionKind::SkipPotion if self.phase == RunPhase::CardReward => {
                self.skip_active_reward(false)
            }
            RunActionKind::PickPotion if self.phase == RunPhase::CardReward => {
                self.pick_potion(action.reward_index)
            }
            RunActionKind::SkipRelic if self.phase == RunPhase::CardReward => {
                self.skip_active_reward(true)
            }
            RunActionKind::PickRelicReward if self.phase == RunPhase::CardReward => {
                self.pick_relic_reward(action.reward_index)
            }
            RunActionKind::OpenReward if self.phase == RunPhase::CardReward => {
                self.open_reward(action.reward_index.ok_or("missing reward index")?)
            }
            RunActionKind::PickSpecialCard if self.phase == RunPhase::CardReward => {
                self.pick_special_card(action.reward_index.ok_or("missing reward index")?)
            }
            RunActionKind::OpenReward if self.phase == RunPhase::Treasure => self.open_treasure_chest(),
            RunActionKind::Collect if self.phase == RunPhase::Treasure => self.collect_treasure(true),
            RunActionKind::SkipRelic if self.phase == RunPhase::Treasure => self.collect_treasure(false),
            RunActionKind::SkipRewards if self.phase == RunPhase::Treasure => self.proceed_treasure(),
            RunActionKind::Collect if self.phase == RunPhase::CardReward => {
                self.collect_gold_reward(action.reward_index.ok_or("missing reward index")?)
            }
            _ => Err("action not valid in current phase"),
        }
    }

    fn use_potion_out_of_combat(&mut self, action: RunAction) -> Result<(), &'static str> {
        if self.out_of_combat_potions_locked() {
            return Err("potion removal is locked by event");
        }
        let slot = action.slot_index.ok_or("missing potion slot")?;
        let id = self
            .run_ctx()
            .potions
            .get(slot)
            .copied()
            .flatten()
            .ok_or("invalid potion slot")?;
        if action.potion_id != Some(id) {
            return Err("potion id mismatch");
        }
        if POTION_INFO[id.index()].usage != PotionUsageType::AnyTime {
            return Err("potion is combat-only");
        }
        if POTION_INFO[id.index()].target == PotionTargetType::AnyPlayer
            && action.target_player_id != Some(PLAYER_ID)
        {
            return Err("invalid potion target player");
        }
        if id == PotionId::Foulpotion {
            if self.native_event_id() == Some(EventId::FakeMerchant) {
                // FakeMerchant.FoulPotionThrown snapshots only remaining stock;
                // unlike MerchantRoom, FoulPotion.OnUse grants no immediate gold.
                let event = self.current_event.take().unwrap();
                self.fake_merchant_loot = vec![RelicId::FakeMerchantsRug];
                for (i, &id) in event.relics.iter().enumerate() {
                    if event.flags & (1 << i) == 0 { self.fake_merchant_loot.push(id); }
                }
                self.run_ctx_mut().potions[slot] = None;
                self.unported = None;
                return self.enter_encounter(RoomType::Monster, EncounterId::FakeMerchantEventEncounter);
            }
            if self.phase != RunPhase::Shop {
                return Err("Foul Potion requires a merchant");
            }
            self.run_ctx_mut().potions[slot] = None;
            treasure::gain_gold(self.run_ctx_mut(), 100);
            return Ok(());
        }
        // Frozen r7 removes the potion before applying its any-time effect.
        self.run_ctx_mut().potions[slot] = None;
        // run: potions/all.py + run_manager.py:_do_use_potion_out_of_combat
        match id {
            PotionId::Ambergris => {
                let run = self.run_ctx_mut();
                run.hp = (run.hp + run.max_hp * 50 / 100).min(run.max_hp);
            }
            PotionId::Bloodpotion => {
                let run = self.run_ctx_mut();
                run.hp = (run.hp + run.max_hp * 20 / 100).min(run.max_hp);
            }
            PotionId::Fruitjuice => {
                let run = self.run_ctx_mut();
                run.max_hp += 5;
                run.hp += 5;
            }
            PotionId::Entropicbrew => loop {
                let has_room = {
                    let run = self.run_ctx();
                    run.potions.iter().any(Option::is_none)
                        || run.potions.len() < run.max_potion_slots as usize
                };
                if !has_room {
                    break;
                }
                // EntropicBrew.OnUse: CreateRandomPotionOutOfCombat with the
                // recipient's NonCombatGeneration stream.
                let Some(potion) = self.roll_potion_with(|rngs| &mut rngs.non_combat_generation) else {
                    break;
                };
                if !shop::procure_potion(self.run_ctx_mut(), potion) {
                    break;
                }
            },
            _ => {
                self.unported = Some("out-of-combat potion effect");
                return Err("out-of-combat potion effect unported");
            }
        }
        Ok(())
    }

    fn out_of_combat_potions_locked(&self) -> bool {
        // PunchOff.TakeThem only changes the page; AnyTime potions remain
        // executable and discardable before entering its retained combat.
        matches!(self.native_event_id(),Some(EventId::TheFutureOfPotions|EventId::StoneOfAllTime|EventId::RanwidTheElder))
    }

    fn resolve_run_choice(&mut self, index: usize) -> Result<(), &'static str> {
        let Some(choice) = self.pending_run_choice.as_mut() else {
            return Err("no pending run choice");
        };
        if choice.is_multi() {
            if !choice.toggle(index) {
                return Err("choice refused");
            }
            // CardSelectorPrefs defaults to automatic completion for fixed
            // counts. RewardSynchronizer explicitly requests manual removal.
            if choice.min_choices == choice.max_choices
                && !matches!(choice.effect, RunChoiceEffect::RemoveReward { .. })
                && choice.selected.len() == choice.max_choices
            {
                let selected = choice.selected.clone();
                let choice = self.pending_run_choice.take().unwrap();
                return self.apply_pending_run_choice(choice, &selected);
            }
            return Ok(());
        }
        if index >= choice.options.len() {
            return Err("choice index out of range");
        }
        let choice = self.pending_run_choice.take().unwrap();
        self.apply_pending_run_choice(choice, &[index])
    }

    fn offer_lead_paperweight_choice(&mut self, count: usize) -> Result<(), &'static str> {
        let mut cards = ArrayVec::<Card, 4>::new();
        let mut chosen = Vec::new();
        for _ in 0..count.min(3) {
            let mut rarity = self.roll_base_card_rarity();
            let candidates = loop {
                let candidates: Vec<CardId> = super::card_pools::cards(CardPool::Colorless, self.is_multiplayer())?
                    .into_iter()
                    .filter(|id| !chosen.contains(id))
                    .filter(|id| {
                        Card::from_factory(*id, false, 0).is_some_and(|card| card.rarity == rarity)
                    })
                    .collect();
                if !candidates.is_empty() || rarity == CardRarity::Rare {
                    break candidates;
                }
                rarity = match rarity {
                    CardRarity::Common => CardRarity::Uncommon,
                    _ => CardRarity::Rare,
                };
            };
            if candidates.is_empty() {
                break;
            }
            let id = {
                let run = self.run_ctx_mut();
                candidates[run.rngs.rewards.choice_index(candidates.len())]
            };
            chosen.push(id);

            // r7 _pick_reward_card always consumes the upgrade roll when roll_upgrade is true.
            let upgrade_roll = self.run_ctx_mut().rngs.rewards.next_float(1.0);
            let scaling = if self.options.ascension >= 7 {
                0.125
            } else {
                0.25
            };
            let upgrade_odds = if rarity == CardRarity::Rare {
                0.0
            } else {
                self.current_act as f64 * scaling
            };
            let iid = self.run_ctx_mut().new_card_id();
            cards.push(
                Card::from_factory(id, upgrade_roll <= upgrade_odds, iid)
                    .ok_or("colorless card factory missing")?,
            );
        }
        self.apply_card_reward_relic_hooks(&mut cards, false);
        self.offer_card_grid("relic:LEAD_PAPERWEIGHT", cards.into_iter().collect(),
            0, 1, true, "Choose a card");
        Ok(())
    }

    fn offer_neow_card_bundles(&mut self) -> Result<(), &'static str> {
        // C# ScrollBoxes.AfterObtained: common/uncommon choices from Owner.Character.CardPool.
        let pool = super::card_pools::cards(self.character.into(), self.is_multiplayer())?;
        let common: Vec<CardId> = pool.iter().copied()
            .filter(|id| card_info(*id, false).is_some_and(|info| info.rarity == CardRarity::Common))
            .collect();
        let uncommon: Vec<CardId> = pool.into_iter()
            .filter(|id| card_info(*id, false).is_some_and(|info| info.rarity == CardRarity::Uncommon))
            .collect();
        let mut used = Vec::<CardId>::new();
        let mut bundles = ArrayVec::<ArrayVec<Card, 3>, 2>::new();
        for _ in 0..2 {
            let mut bundle = ArrayVec::<Card, 3>::new();
            // ScrollBoxes.cs:73-78: Defect rolls before EACH bundle. A Claw
            // bundle skips all ordinary selections and does not mark IDs used.
            if self.character==Character::Defect
                && self.run_ctx_mut().rngs.rewards.next_int_exclusive(0,100)<1 {
                for _ in 0..3 {
                    let iid=self.run_ctx_mut().new_card_id();
                    bundle.push(Card::from_factory(CardId::Claw,false,iid).ok_or("Claw factory missing")?);
                }
                bundles.push(bundle);
                continue;
            }
            for _ in 0..2 {
                let candidates: Vec<CardId> = common
                    .iter()
                    .copied()
                    .filter(|id| !used.contains(id))
                    .collect();
                if candidates.is_empty() {
                    return Err("Scroll Boxes common pool exhausted");
                }
                let pick = self
                    .run_ctx_mut()
                    .rngs
                    .rewards
                    .choice_index(candidates.len());
                let id = candidates[pick];
                used.push(id);
                let iid = self.run_ctx_mut().new_card_id();
                bundle.push(Card::from_factory(id, false, iid).ok_or("card factory missing")?);
            }
            let candidates: Vec<CardId> = uncommon
                .iter()
                .copied()
                .filter(|id| !used.contains(id))
                .collect();
            if candidates.is_empty() {
                return Err("Scroll Boxes uncommon pool exhausted");
            }
            let pick = self
                .run_ctx_mut()
                .rngs
                .rewards
                .choice_index(candidates.len());
            let id = candidates[pick];
            used.push(id);
            let iid = self.run_ctx_mut().new_card_id();
            bundle.push(Card::from_factory(id, false, iid).ok_or("card factory missing")?);
            bundles.push(bundle);
        }
        self.reward = RewardState::default();
        self.reward.items.push(RewardItem {
            kind: RewardItemKind::CardBundles { bundles },
            consumed: false,
            skippable: false,
            skip_completes: true,
            add_injury_after: false,
            neows_bones_final: false,
        });
        self.reward.active = Some(0);
        self.phase = RunPhase::CardReward;
        Ok(())
    }
}

/// Whether `key` names a selector or event-option table shape admitted by evidence recorded
/// from the original game. The list holds SHA-256 digests of those keys (hex, one per line);
/// the keys themselves contain the game's option text and are not published.
pub fn recorded_selector_key(key:&str) -> bool {
    use sha2::{Digest,Sha256};
    let digest:String=Sha256::digest(key.as_bytes()).iter().map(|b|format!("{b:02x}")).collect();
    include_str!("selector_shapes.sha256").lines().any(|line|line==digest)
}
