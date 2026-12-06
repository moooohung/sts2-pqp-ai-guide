//! Map travel, combat carryback and act transitions.

use super::*;
use crate::run::{mp, rooms};

impl RunManager {
    /// Dowsing.BeforeRoomEntered at an Unknown point's first room; completed
    /// quests TransformTo<Abundance> (CardCmd.Transform: remove, deck append).
    pub(super) fn dowsing_before_room_entered(&mut self) -> Result<(), &'static str> {
        let completed: Vec<_> = rooms::dowsing_enter_unknown(&mut self.run_ctx_mut().deck)
            .into_iter().map(|i| self.run_ctx().deck[i].instance_id).collect();
        for instance_id in completed {
            let index = self.run_ctx().deck.iter().position(|c| c.instance_id == instance_id)
                .ok_or("Dowsing quest card missing")?;
            let owner = self.run_ctx().deck[index].owner;
            let iid = self.run_ctx_mut().new_card_id();
            let mut replacement = Card::from_factory(CardId::Abundance, false, iid).ok_or("Abundance factory")?;
            replacement.owner = owner;
            self.run_ctx_mut().remove_run_deck_card(index);
            self.add_card_instance_to_deck(replacement)?;
        }
        Ok(())
    }

    #[inline]
    pub(super) fn winged_boots_free_travel(&self) -> bool {
        self.run_ctx()
            .owned_relics(crate::combat::PLAYER)
            .any(|relic| relic.id == RelicId::WingedBoots && relic.enabled && relic.counter < 3)
    }

    pub(super) fn resolve_unknown_room(&mut self, child_all_shop: bool) -> RoomType {
        // run: run/odds.py:65
        let unknown_history_count = self
            .map_history
            .iter()
            .filter(|entry| entry.map_point_type == MapPointType::Unknown)
            .count();
        if self.options.number_of_runs == 0 {
            if unknown_history_count < 2 {
                return RoomType::Event;
            }
            if unknown_history_count == 2 {
                return RoomType::Monster;
            }
        }

        // MONSTER, ELITE, TREASURE, SHOP, EVENT. EVENT is the default fallback.
        let mut allowed = [true, true, true, true, true];
        // run: run/run_state.py:1994
        if child_all_shop
            || self
                .map_history
                .last()
                .is_some_and(|entry| entry.room_type == RoomType::Shop)
        {
            allowed[3] = false;
        }

        // run: cards/status.py:1842
        if self.current_act == 2
            && self
                .run_ctx()
                .deck
                .iter()
                .any(|card| card.id == CardId::LanternKey)
        {
            allowed = [false, false, false, false, true];
        }
        // run: relics/common.py:243
        if self
            .run_ctx()
            .has_owned_relic(crate::combat::PLAYER, RelicId::JuzuBracelet)
        {
            allowed[0] = false;
            allowed[1] = false;
        }
        if rooms::dowsing_blocks_combat(&self.run_ctx().deck) {
            allowed[0] = false;
            allowed[1] = false;
        }
        // GoldenCompass.cs:48-55 only restricts the acquisition act. Preserve
        // the unknown-room roll and odds update even when Event is the sole type.
        let compass = self.run_ctx().owned_relics(crate::combat::PLAYER)
            .find(|r| r.id == RelicId::GoldenCompass).map(|r| (r.flag1, r.counter2));
        if let Some((known, act)) = compass {
            if !known {
                self.unported = Some("GoldenCompass acquisition act missing");
                return RoomType::Event;
            }
            if act == self.current_act as i32 {
                allowed = [false, false, false, false, true];
            }
        }

        let room_types = [
            RoomType::Monster,
            RoomType::Elite,
            RoomType::Treasure,
            RoomType::Shop,
        ];
        let mut result = RoomType::Event;
        if !allowed[4] {
            if let Some((i, _)) = allowed[..4]
                .iter()
                .enumerate()
                .find(|(_, enabled)| **enabled)
            {
                result = room_types[i];
            }
        }

        let roll = self.run_ctx_mut().rngs.unknown_map_point.next_float(1.0) as f32;
        let mut cumulative = 0.0;
        for i in 0..4 {
            if !allowed[i] || self.unknown_odds[i] < 0.0 {
                continue;
            }
            cumulative += self.unknown_odds[i];
            if roll <= cumulative {
                result = room_types[i];
                break;
            }
        }
        for i in 0..4 {
            if result == room_types[i] {
                self.unknown_odds[i] = UNKNOWN_BASE[i];
            } else if allowed[i] {
                self.unknown_odds[i] += UNKNOWN_BASE[i];
            }
        }
        result
    }

    pub(super) fn move_to(&mut self, coord: Coord) -> Result<(), &'static str> {
        if self.phase != RunPhase::MapChoice {
            return Err("not at map choice");
        }
        let free_travel = self.winged_boots_free_travel();
        let (dest, point_type, child_all_shop, used_flight) = {
            let map = self.acts[self.current_act].map.as_ref().ok_or("no map")?;
            let dest = map.point_index(coord).ok_or("unknown map point")?;
            let reachable = if self.visited_points.is_empty() {
                dest == map.start
            } else if free_travel {
                let row = map.points[self.current_point as usize].coord.row + 1;
                map.points[dest as usize].coord.row == row
            } else {
                map.points[self.current_point as usize]
                    .children
                    .contains(&dest)
            };
            if !reachable {
                return Err("unreachable map point");
            }
            let point = &map.points[dest as usize];
            let child_all_shop = !point.children.is_empty()
                && point
                    .children
                    .iter()
                    .all(|child| map.points[*child as usize].point_type == MapPointType::Shop);
            let used_flight = !self.visited_points.is_empty()
                && free_travel
                && !map.points[self.current_point as usize]
                    .children
                    .contains(&dest);
            (dest, point.point_type, child_all_shop, used_flight)
        };

        // run: run/run_manager.py:1685
        let room = match point_type {
            MapPointType::Monster => RoomType::Monster,
            MapPointType::Elite => RoomType::Elite,
            MapPointType::Boss => RoomType::Boss,
            MapPointType::Shop => RoomType::Shop,
            MapPointType::RestSite => RoomType::RestSite,
            MapPointType::Treasure => RoomType::Treasure,
            MapPointType::Ancient => RoomType::Event,
            MapPointType::Unknown => self.resolve_unknown_room(child_all_shop),
            MapPointType::Unassigned => return Err("unassigned map point"),
        };

        if used_flight {
            // run: relics/ancient_new.py:361
            if let Some(relic) = self
                .run_ctx_mut()
                .owned_relics_mut(crate::combat::PLAYER)
                .find(|relic| relic.id == RelicId::WingedBoots)
            {
                relic.counter += 1;
                if relic.counter >= 3 {
                    relic.enabled = false;
                }
            }
        }
        self.current_point = dest;
        self.visited_points.push(dest);
        self.act_floor = coord.row + 1;
        let run = self.run_ctx_mut();
        run.total_floor += 1;
        run.coord = Some((coord.col, coord.row));
        self.run_ctx_mut().room_type = room;
        // run: run/run_state.py:1905
        self.map_history.push(MapHistoryEntry {
            act_index: self.current_act,
            map_point_type: point_type,
            room_type: room,
            encounter_id: None,
        });
        if point_type == MapPointType::Unknown {
            self.dowsing_before_room_entered()?;
        }
        match room {
            RoomType::Monster | RoomType::Elite | RoomType::Boss => {
                rest::after_room_entered(self.run_ctx_mut(), room, point_type);
                self.enter_combat(room)?;
                self.map_history.last_mut().expect("entered map point").encounter_id = self.encounter_id;
                Ok(())
            }
            RoomType::Event => {
                rest::after_room_entered(self.run_ctx_mut(), room, point_type);
                self.enter_event_room(point_type == MapPointType::Ancient)
            }
            RoomType::Shop => self.enter_shop(point_type),
            RoomType::RestSite => {
                rest::after_room_entered(self.run_ctx_mut(), room, point_type);
                self.enter_rest_site()
            }
            RoomType::Treasure => {
                rest::after_room_entered(self.run_ctx_mut(), room, point_type);
                self.enter_treasure()
            }
        }
    }

    pub(super) fn take_run_from_owner(&mut self) -> RunCtx {
        if let Some(old) = self.combat.take() {
            old.run
        } else {
            self.run.take().expect("run owner")
        }
    }

    pub(super) fn enter_combat(&mut self, room: RoomType) -> Result<(), &'static str> {
        let encounter = {
            let act = &mut self.acts[self.current_act];
            match room {
                RoomType::Monster => {
                    let id = *act
                        .rooms
                        .normal
                        .get(act.normal_cursor)
                        .ok_or("normal encounter sequence exhausted")?;
                    act.normal_cursor += 1;
                    id
                }
                RoomType::Elite => {
                    let id = *act
                        .rooms
                        .elite
                        .get(act.elite_cursor)
                        .ok_or("elite encounter sequence exhausted")?;
                    act.elite_cursor += 1;
                    id
                }
                RoomType::Boss => {
                    let map = act.map.as_ref().unwrap();
                    if map.second_boss == Some(self.current_point) {
                        act.rooms.second_boss.unwrap_or(act.rooms.boss)
                    } else {
                        act.rooms.boss
                    }
                }
                _ => return Err("not a combat room"),
            }
        };
        self.enter_encounter(room, encounter)
    }

    pub(super) fn enter_encounter(&mut self, room: RoomType, encounter: EncounterId) -> Result<(), &'static str> {
        if room == RoomType::Boss {
            let act = &self.acts[self.current_act];
            if Some(encounter) == act.rooms.second_boss || encounter == act.rooms.boss {
                // DreadRunModel.RemoveDominionIfRoomIsBoss runs before CombatRoom construction.
                self.run_ctx_mut().dominion = None;
            }
        }
        self.encounter_id = Some(encounter);
        let combat_seed = self.manager_rng.next_int(0, INT_MAX) as u64;
        let run_seed = self.run_ctx().rngs.seed;
        let floor = self.run_ctx().total_floor;
        let mut run = self.take_run_from_owner();
        run.room_type = room;
        let mut combat = Combat::new_for_character(run, combat_seed, self.character);
        // C# CombatState retains each Player.Character; generated combat cards
        // (Metamorphosis, etc.) must use that owner's pool, not its deck colors.
        combat.set_character_pool(crate::combat::PLAYER, self.character)?;
        let encounter_seed = run_seed
            .wrapping_add(floor as u64)
            .wrapping_add(deterministic_hash64(encounter.name()));
        let mut enc_rng = Rng::new(encounter_seed);
        combat.setup_encounter_id(encounter, &mut enc_rng);
        crate::dread::apply_dominion(&mut combat, encounter, room);
        combat.start_combat();
        self.combat = Some(combat);
        self.phase = RunPhase::Combat;
        Ok(())
    }

    pub(super) fn after_combat_action(&mut self) -> Result<(), &'static str> {
        let (won, room) = {
            let Some(c) = self.combat.as_mut() else {
                return Err("no combat");
            };
            // Until a multiplayer run constructor supplies the persistent roster,
            // never infer run ownership from an externally extended combat.
            if c.players.len() != self.player_count || self.player_count != 1 {
                self.unported = Some("multiplayer run construction is unported");
                return Ok(());
            }
            if let Some(fault) = c.fault {
                self.unported = Some(fault);
                return Ok(());
            }
            if !c.is_over {
                return Ok(());
            }
            let hp = c.player().hp;
            let max_hp = c.player().max_hp;
            c.run.hp = hp;
            c.run.max_hp = max_hp;
            (c.won, c.run.room_type)
        };
        if !won {
            self.fake_merchant_loot.clear();
            self.lantern_key_reward = None;
            self.phase = RunPhase::RunOver;
            return Ok(());
        }
        self.win_history.note_win(room, self.run_ctx().total_floor);
        // Combat::end_combat already fires Guilty.AfterCombatEnd on run.deck.
        // Calling it again here would count each victory twice.
        if self.current_event.as_ref().is_some_and(|e| e.id == EventId::BattlewornDummy) {
            self.resume_battleworn_dummy()?;
        } else {
            self.generate_combat_rewards(room);
        }
        Ok(())
    }

    pub(super) fn transition_next_act(&mut self) -> Result<(), &'static str> {
        if self.current_act + 1 >= self.acts.len() {
            self.phase = RunPhase::RunOver;
            return Ok(());
        }
        self.set_act_internal(self.current_act+1)
    }

    pub(super) fn set_act_internal(&mut self,act:usize)->Result<(),&'static str> {
        if act>=self.acts.len() {return Err("debug act does not exist");}
        self.current_act=act;
        self.act_floor = 0;
        let def = self.acts[self.current_act].def;
        let mut map = generate_act_map(
            def.num_rooms,
            &mut self.map_rngs[self.current_act],
            self.options.ascension,
            self.current_act,
        );
        // C# SpoilsMap.AfterCreated / ModifyGeneratedMap: only Act 2 and only
        // while this quest card remains in the deck. The ordinary map was
        // generated first, so its act_N_map stream still advances normally.
        if self.current_act == 1
            && self.run_ctx().deck.iter().any(|card| card.id == CardId::SpoilsMap)
        {
            map = generate_spoils_act_map(def.num_rooms, self.run_ctx().rngs.seed,
                self.options.ascension, self.current_act);
            // C# SpoilsMap.ModifyGeneratedMapLate / AfterMapGenerated: remember
            // the treasure coordinate by attaching each held quest instance.
            if let Some(treasure) = map.points.iter_mut()
                .find(|point| point.point_type == MapPointType::Treasure)
            {
                treasure.spoils_quests.extend(self.run_ctx().deck.iter()
                    .filter(|card| card.id == CardId::SpoilsMap)
                    .map(|card| card.instance_id));
            }
        }
        let start = map.start;
        self.acts[self.current_act].map = Some(map);
        self.current_point = start;
        self.visited_points.clear();
        self.unknown_odds = UNKNOWN_BASE;
        let current_act = self.current_act as i32;
        let dominion = if self.run_ctx().game_mode == crate::dread::GameMode::Dread {
            let act = &self.acts[self.current_act];
            Some(crate::dread::Dominion::for_encounter(act.rooms.second_boss.unwrap_or(act.rooms.boss)))
        } else {
            None
        };
        let add_bane = dominion.is_some() && self.current_act > 0;
        let run = self.run_ctx_mut();
        run.act_index = current_act;
        run.coord = None;
        if dominion.is_some() {
            run.dominion = dominion.flatten();
        }
        if add_bane {
            // DreadRunModel.AfterActEntered adds one Ascender's Bane per player.
            let floor = run.total_floor;
            let id = run.new_card_id();
            let mut bane = Card::from_factory(CardId::AscendersBane, false, id)
                .ok_or("ascenders bane factory")?;
            bane.floor_added_to_deck = Some(floor);
            self.add_card_instance_to_deck(bane)?;
        }
        self.phase = RunPhase::MapChoice;
        Ok(())
    }

    /// Fresh-run subset of Core/DevConsole/ConsoleCommands/ActConsoleCmd.cs
    /// (integer argument -> RunManager.EnterAct -> SetActInternal, no inventory
    /// or HP grants), followed by RoomConsoleCmd.cs "room boss".
    /// C# Runs/RunManager.cs:881-946 appends history without visiting a map
    /// coordinate; RunState.cs:339-355 therefore increments TotalFloor only.
    pub fn new_debug_late_boss(seed:u64,options:RunOptions,character:mp::Character,act:usize)
        ->Result<Self,&'static str> {
        let mut mgr=Self::new_debug_act(seed,options,character,act)?;
        mgr.map_history.push(MapHistoryEntry{act_index:act,map_point_type:MapPointType::Boss,room_type:RoomType::Boss,encounter_id:None});
        mgr.run_ctx_mut().total_floor+=1;
        let encounter=mgr.acts[act].rooms.boss;
        rest::after_room_entered(mgr.run_ctx_mut(),RoomType::Boss,MapPointType::Boss);
        mgr.enter_encounter(RoomType::Boss,encounter)?;
        Ok(mgr)
    }

    /// ActConsoleCmd.cs integer argument -> EnterAct -> SetActInternal.
    /// Starts on MapRoom with no visited coordinate; the starting Ancient
    /// remains the first legal destination, not an implicitly visited node.
    pub fn new_debug_act(seed:u64,options:RunOptions,character:mp::Character,act:usize)
        ->Result<Self,&'static str> {
        let mgr=Self::new_for_character(seed,options,character);
        mgr.debug_enter_act(act)
    }

    pub fn debug_enter_act(mut self,act:usize)->Result<Self,&'static str> {
        if !(1..=2).contains(&act) {return Err("debug coverage requires Act 2 or 3");}
        self.set_act_internal(act)?;self.unported=None;
        Ok(self)
    }

    /// WinConsoleCmd.cs kills a snapshot of enemies, strips their powers and
    /// checks victory, then uses the ordinary run carryback/reward continuation.
    pub fn debug_win_combat(&mut self)->Result<(),&'static str> {
        if self.phase!=RunPhase::Combat {return Err("debug win requires combat");}
        let combat=self.combat.as_mut().ok_or("combat missing")?;
        if !combat.is_over {combat.debug_win_combat()?;}
        self.after_combat_action()
    }
}
