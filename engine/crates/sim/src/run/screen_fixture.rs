//! Stages a mid-run screen from facts read out of the original game, so a test can compare the native encoder's
//! observation with the advisor's live projection of the very same state. Nothing here is part of a run: it only
//! overwrites the fields a screen exposes to the observation.
use super::*;

/// One seat's inventory as the game holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct SeatFixture {
    pub hp: i32,
    pub max_hp: i32,
    pub gold: i32,
    pub max_potion_slots: i32,
    pub potions: Vec<Option<PotionId>>,
    pub relics: Vec<RelicId>,
    pub deck: Vec<(CardId, bool)>,
}

/// The run around a staged screen.
#[derive(Clone, Debug)]
pub struct RunFixture {
    /// The act the screen is in (0-based). Its map, and so the second boss, depends on it: only the last act of an
    /// Ascension 10+ run has one.
    pub act_index: usize,
    /// Map coordinates `(col, row)` of every room entered this act, the screen's room last.
    pub visited: Vec<(i32, i32)>,
    pub total_floor: i32,
    /// The act's boss encounters as the game holds them. A run rebuilt from the seed draws its own, which the
    /// game's save need not agree with, so the staged screen takes the game's.
    pub boss: EncounterId,
    pub second_boss: Option<EncounterId>,
    /// Every seat in slot order; a solo run has one.
    pub seats: Vec<SeatFixture>,
}

/// A RewardsSet entry in the screen's display order.
#[derive(Clone, Debug)]
pub enum RewardFixture {
    Gold(i32),
    SpecialCard(CardId, bool),
    /// A combat's CardReward: its generated options make it rerollable (Driftwood) and sacrificeable (Pael's Wing).
    Cards(Vec<(CardId, bool)>),
    CardRemoval,
}

impl RunManager {
    /// The run, its act, map position, bosses and the seat's inventory, in `room`.
    pub fn stage_run_fixture(&mut self, fixture: &RunFixture, room: RoomType) -> Result<(), String> {
        let [seat] = fixture.seats.as_slice() else { return Err("a solo run has one seat".into()) };
        // The act comes first: the visited rooms are coordinates of its map and the bosses are its own. A run is
        // rebuilt in act 0, so a later act is entered the way play enters it (its map drawn from its own stream).
        // The deck goes in before that, because a held Spoils Map changes the map the act generates.
        let ctx = self.run_ctx_mut();
        ctx.deck.clear();
        for &(id, upgraded) in &seat.deck {
            let instance = ctx.new_card_id();
            ctx.deck.push(Card::from_factory(id, upgraded, instance).ok_or("deck card has no factory")?);
        }
        if fixture.act_index != self.current_act {
            self.set_act_internal(fixture.act_index).map_err(|e| format!("act {}: {e}", fixture.act_index))?;
        }
        let map = self.visible_map().ok_or("run has no map")?;
        let indices = fixture.visited.iter().map(|&(col, row)| map.points.iter()
            .position(|point| point.coord == Coord::new(col, row)).and_then(|index| u8::try_from(index).ok())
            .ok_or_else(|| format!("map has no point ({col}, {row})"))).collect::<Result<Vec<_>, _>>()?;
        let has_second_boss = map.second_boss.is_some();
        let &(col, row) = fixture.visited.last().ok_or("no visited room")?;
        if has_second_boss != fixture.second_boss.is_some() {
            return Err("the staged map and the game's act disagree on whether there is a second boss".into());
        }
        let rooms = &mut self.acts[self.current_act].rooms;
        rooms.boss = fixture.boss;
        rooms.public_boss = crate::identity::PublicBossId::from_name(fixture.boss.name()).ok_or("the game's boss has no public identity")?;
        rooms.second_boss = fixture.second_boss;
        self.visited_points = indices.into_iter().collect();
        let ctx = self.run_ctx_mut();
        ctx.coord = Some((col, row));
        ctx.room_type = room;
        ctx.total_floor = fixture.total_floor;
        ctx.hp = seat.hp;
        ctx.max_hp = seat.max_hp;
        ctx.gold = seat.gold;
        ctx.max_potion_slots = seat.max_potion_slots;
        ctx.potions = seat.potions.clone();
        ctx.relics = seat.relics.iter().map(|&id| Relic::new(id)).collect();
        self.run_choice = None;
        self.unported = None;
        Ok(())
    }

    /// A rewards screen after a monster room; `open` is the card reward whose card screen is open.
    pub fn stage_rewards_fixture(&mut self, fixture: &RunFixture, rewards: &[RewardFixture], open: Option<usize>) -> Result<(), String> {
        self.stage_run_fixture(fixture, RoomType::Monster)?;
        let ctx = self.run_ctx_mut();
        let mut card = |&(id, upgraded): &(CardId, bool)| -> Result<Card, String> {
            let instance = ctx.new_card_id();
            Card::from_factory(id, upgraded, instance).ok_or_else(|| format!("reward card {id:?} has no factory"))
        };
        let mut items = Vec::with_capacity(rewards.len());
        for reward in rewards {
            let kind = match reward {
                RewardFixture::Gold(amount) => RewardItemKind::Gold(*amount),
                RewardFixture::SpecialCard(id, upgraded) =>
                    RewardItemKind::SpecialCard { owner: crate::combat::PLAYER, card: card(&(*id, *upgraded))? },
                RewardFixture::Cards(cards) => {
                    let mut offered = ArrayVec::new();
                    for entry in cards { offered.try_push(card(entry)?).map_err(|_| "too many reward cards")?; }
                    RewardItemKind::Card { cards: offered, closed: false,
                        reroll: Some(CardRewardRerollOptions::Encounter(RoomType::Monster)), progress: Default::default() }
                }
                RewardFixture::CardRemoval => RewardItemKind::CardRemoval { owner: crate::combat::PLAYER },
            };
            // Skipping a card screen leaves its reward on the rewards screen; every other skip completes it.
            let skip_completes = !matches!(kind, RewardItemKind::Card { .. });
            items.push(RewardItem { kind, consumed: false, skippable: true, skip_completes,
                add_injury_after: false, neows_bones_final: false });
        }
        if open.is_some_and(|index| !matches!(items.get(index).map(|item| &item.kind), Some(RewardItemKind::Card { .. }))) {
            return Err("only a card reward opens a card screen".into());
        }
        self.reward = RewardState { items, active: open, ..RewardState::default() };
        self.phase = RunPhase::CardReward;
        Ok(())
    }

    /// A treasure room before its chest is opened, the chest holding `relic`.
    pub fn stage_treasure_fixture(&mut self, fixture: &RunFixture, relic: RelicId) -> Result<(), String> {
        self.stage_run_fixture(fixture, RoomType::Treasure)?;
        self.treasure_relic = Some(relic);
        self.treasure_opened = false;
        self.phase = RunPhase::Treasure;
        Ok(())
    }

    /// A combat against `encounter` at its first player turn, begun as CombatFullProbe.Run begins the game's
    /// (tests/fool_combat_capture_0114.rs `enter`): the room's relic hooks, the encounter's monsters, combat start.
    pub fn stage_combat_fixture(&mut self, fixture: &RunFixture, encounter: EncounterId, room: RoomType) -> Result<(), String> {
        self.stage_run_fixture(fixture, room)?;
        let (run_seed, floor) = (self.run_ctx().rngs.seed, self.run_ctx().total_floor);
        let run = self.take_run_from_owner();
        let mut combat = Combat::new_for_character(run, 1, self.character);
        combat.set_character_pool(crate::combat::PLAYER, self.character)?;
        let mut encounter_rng = Rng::new(crate::content::encounter_seed(run_seed, floor, encounter));
        combat.relic_base_room_entered();
        combat.setup_encounter_id(encounter, &mut encounter_rng);
        combat.start_combat();
        if let Some(fault) = combat.fault { return Err(fault.into()); }
        self.encounter_id = Some(encounter);
        self.combat = Some(combat);
        self.phase = RunPhase::Combat;
        Ok(())
    }

    /// An event room on the event's first page.
    pub fn stage_event_fixture(&mut self, fixture: &RunFixture, event: EventId) -> Result<(), String> {
        self.stage_run_fixture(fixture, RoomType::Event)?;
        let run = self.run_ctx();
        // The rest heal an event reads, as event_entry.rs enter_event_room computes it.
        let rest_heal = run.max_hp * 3 / 10 + if run.has_owned_relic(crate::combat::PLAYER, RelicId::RegalPillow) { 15 } else { 0 };
        self.current_event = Some(crate::run::events::initialize(event, run.rngs.seed, run.gold, rest_heal, run.hp, run.max_hp)
            .ok_or_else(|| format!("event {event:?} has no simulator initial state"))?);
        self.phase = RunPhase::Event;
        self.refresh_event_option_locks();
        Ok(())
    }
}
