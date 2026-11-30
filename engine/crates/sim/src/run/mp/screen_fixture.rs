//! Stages a party screen from facts read out of the original game, so a test can compare the native encoder's
//! observation of a seat with the advisor's live projection of the very same state. The room is entered the way
//! play enters it; only the fields the game's facts name are then overwritten.
use super::MpRun;
use crate::card::Card;
use crate::relic::Relic;
use crate::run::manager::merchant_fixture::ShopFixture;
use crate::run::manager::screen_fixture::RunFixture;
use crate::run::Coord;
use crate::tables::{MapPointType, RelicId};

impl MpRun {
    /// The party's run, map position, bosses and every seat's inventory, in the room a `kind` point opens.
    fn stage_party_fixture(&mut self, fixture: &RunFixture, kind: MapPointType) -> Result<(), String> {
        let act = self.world.run.act_index;
        if usize::try_from(act).ok() != Some(fixture.act_index) {
            return Err(format!("a party fixture is staged in the run's act {act}, not act {}", fixture.act_index));
        }
        if fixture.seats.len() != self.roster.players().len() { return Err("the party and the game's seats differ".into()); }
        let visited = fixture.visited.iter().map(|&(col, row)| {
            let coord = Coord::new(col, row);
            self.world.map.point(coord).map(|_| (act, coord)).ok_or_else(|| format!("map has no point ({col}, {row})"))
        }).collect::<Result<Vec<_>, _>>()?;
        let coord = visited.last().ok_or("no visited room")?.1;
        if self.world.map.second_boss.is_some() != fixture.second_boss.is_some() {
            return Err("the staged map and the game's act disagree on whether there is a second boss".into());
        }
        let rooms = &mut self.world.encounters;
        rooms.boss = fixture.boss;
        rooms.public_boss = crate::identity::PublicBossId::from_name(fixture.boss.name()).ok_or("the game's boss has no public identity")?;
        rooms.second_boss = fixture.second_boss;
        self.world.visited = visited;
        self.world.run.coord = Some((coord.col, coord.row));
        self.world.run.total_floor = fixture.total_floor;
        for (slot, seat) in fixture.seats.iter().enumerate() {
            let mut deck = Vec::with_capacity(seat.deck.len());
            for &(id, upgraded) in &seat.deck {
                self.roster.next_card_id += 1;
                let mut card = Card::from_factory(id, upgraded, self.roster.next_card_id).ok_or("deck card has no factory")?;
                card.owner = slot as u8;
                deck.push(card);
            }
            let player = self.roster.player_mut(slot).ok_or("missing seat")?;
            player.hp = seat.hp;
            player.max_hp = seat.max_hp;
            player.gold = seat.gold;
            player.max_potion_slots = usize::try_from(seat.max_potion_slots).map_err(|_| "potion slots")?;
            player.potions = seat.potions.clone();
            player.relics = seat.relics.iter().map(|&id| Relic { owner: slot as u8, ..Relic::new(id) }).collect();
            player.deck = deck;
        }
        self.world.run.next_card_id = self.roster.next_card_id;
        self.enter_noncombat(kind, coord).map_err(str::to_string)
    }

    /// A treasure room: the game's relics, each seat's chest and each received vote (`None` a skip).
    pub fn stage_treasure_fixture(&mut self, fixture: &RunFixture, relics: &[RelicId], opened: &[bool],
        votes: &[Option<Option<usize>>]) -> Result<(), String> {
        self.stage_party_fixture(fixture, MapPointType::Treasure)?;
        let seats = self.roster.players().len();
        if opened.len() != seats || votes.len() != seats { return Err("one chest and one vote per seat".into()); }
        self.treasure_relics = relics.to_vec();
        self.treasure_opened = opened.to_vec();
        self.treasure_votes = votes.to_vec();
        self.treasure_round = 0;
        self.buffered_treasure_votes.clear();
        Ok(())
    }

    /// A merchant room whose `seat` stocks the game's inventory.
    pub fn stage_shop_fixture(&mut self, fixture: &RunFixture, seat: usize, shop: &ShopFixture) -> Result<(), String> {
        self.stage_party_fixture(fixture, MapPointType::Shop)?;
        let character = self.roster.player(seat).ok_or("missing seat")?.character;
        let next = &mut self.roster.next_card_id;
        let mut state = shop.state(character, || { *next += 1; *next })?;
        state.multiplayer = true;
        for entry in state.cards.iter_mut().chain(state.colorless_cards.iter_mut()) {
            if let Some(card) = &mut entry.card { card.owner = seat as u8; }
        }
        self.world.run.next_card_id = self.roster.next_card_id;
        self.shops[seat] = state;
        Ok(())
    }

    /// A rest site, every seat's options as the simulator generates them.
    pub fn stage_rest_fixture(&mut self, fixture: &RunFixture) -> Result<(), String> {
        self.stage_party_fixture(fixture, MapPointType::RestSite)
    }
}
