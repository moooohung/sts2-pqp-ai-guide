//! Read-only public-input trailer state.

use super::*;
use crate::identity::{EventId, EventOptionId};
use crate::run::rooms;

#[derive(Clone, Copy, Debug)]
pub struct NativeUnknownRoomOdds {
    pub probabilities: [i32; 5],
    pub blacklist_mask: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct NativePublicRun {
    pub removals_used: i32,
    pub next_removal_price: i32,
    pub act_normal_visited: i32,
    pub act_elite_visited: i32,
    pub act_weak_pool_len: i32,
    pub last_normal_encounter: Option<EncounterId>,
    pub last_elite_encounter: Option<EncounterId>,
}

#[derive(Clone, Copy, Debug)]
pub struct NativeEventStructRef {
    pub option_index: usize,
    pub role: i32,
    pub relic: RelicId,
}

impl RunManager {
    pub fn native_public_run(&self) -> NativePublicRun {
        let mut normal_visited = 0;
        let mut elite_visited = 0;
        let mut last_normal_encounter = None;
        let mut last_elite_encounter = None;
        for entry in self
            .map_history
            .iter()
            .filter(|entry| entry.act_index == self.current_act)
        {
            match entry.room_type {
                RoomType::Monster => {
                    normal_visited += 1;
                    if entry.encounter_id.is_some() {
                        last_normal_encounter = entry.encounter_id;
                    }
                }
                RoomType::Elite => {
                    elite_visited += 1;
                    if entry.encounter_id.is_some() {
                        last_elite_encounter = entry.encounter_id;
                    }
                }
                _ => {}
            }
        }
        let removals_used = self.shop_removals_used as i32;
        let base = shop::card_removal_base_price(self.run_ctx().ascension, self.shop_removals_used);
        NativePublicRun {
            removals_used,
            next_removal_price: shop::merchant_price_modifiers(self.run_ctx(), base).max(0),
            act_normal_visited: normal_visited,
            act_elite_visited: elite_visited,
            act_weak_pool_len: self.acts[self.current_act].def.weak_count as i32,
            last_normal_encounter,
            last_elite_encounter,
        }
    }

    /// UnknownMapPointOdds.Roll's public probability mass, without consuming its RNG.
    pub fn native_unknown_room_odds(
        &self,
        child_all_shop: bool,
        force_blacklist_shop: bool,
    ) -> NativeUnknownRoomOdds {
        let unknown_count = self
            .map_history
            .iter()
            .filter(|entry| entry.map_point_type == MapPointType::Unknown)
            .count();
        if self.options.number_of_runs == 0 {
            if unknown_count < 2 {
                return NativeUnknownRoomOdds {
                    probabilities: [0, 0, 0, 0, 10000],
                    blacklist_mask: 0,
                };
            }
            if unknown_count == 2 {
                return NativeUnknownRoomOdds {
                    probabilities: [10000, 0, 0, 0, 0],
                    blacklist_mask: 0,
                };
            }
        }

        let shop_blacklisted = force_blacklist_shop
            || child_all_shop
            || self
                .map_history
                .last()
                .is_some_and(|entry| entry.room_type == RoomType::Shop);
        let lantern_only = self.current_act == 2
            && self
                .run_ctx()
                .deck
                .iter()
                .any(|card| card.id == CardId::LanternKey);
        let juzu = self
            .run_ctx()
            .has_owned_relic(crate::combat::PLAYER, RelicId::JuzuBracelet);
        let dowsing = rooms::dowsing_blocks_combat(&self.run_ctx().deck);
        let compass_event_only = self
            .run_ctx()
            .owned_relics(crate::combat::PLAYER)
            .find(|relic| relic.id == RelicId::GoldenCompass)
            .is_some_and(|relic| !relic.flag1 || relic.counter2 == self.current_act as i32);
        let mut allowed = [true, true, true, true, true];
        if shop_blacklisted {
            allowed[3] = false;
        }
        if lantern_only || compass_event_only {
            allowed = [false, false, false, false, true];
        }
        if juzu || dowsing {
            allowed[0] = false;
            allowed[1] = false;
        }
        if !allowed.iter().any(|&value| value) {
            return NativeUnknownRoomOdds {
                probabilities: [0, 0, 0, 0, 10000],
                blacklist_mask: 0,
            };
        }

        // The trailer flags describe BuildRoomTypeBlacklist, not later hook removals.
        let mut blacklist_mask = 0;
        if shop_blacklisted {
            blacklist_mask |= 1;
        }
        let fallback = if allowed[4] {
            4
        } else {
            allowed.iter().position(|&value| value).unwrap_or(4)
        };
        let mut probabilities = [0.0f64; 5];
        let mut remaining = 1.0f64;
        for (slot, raw) in self.unknown_odds.iter().take(4).enumerate() {
            if allowed[slot] && *raw >= 0.0 && remaining > 0.0 {
                let take = remaining.min(f64::from(*raw).max(0.0));
                probabilities[slot] += take;
                remaining -= take;
            }
        }
        if remaining > 0.0 {
            probabilities[fallback] += remaining;
        }

        let mut quantized = [0i32; 5];
        let mut fractions = [0.0f64; 5];
        let mut sum = 0i32;
        for slot in 0..5 {
            let scaled = probabilities[slot] * 10000.0;
            quantized[slot] = scaled.floor().max(0.0) as i32;
            fractions[slot] = scaled - quantized[slot] as f64;
            sum += quantized[slot];
        }
        let mut deficit = 10000 - sum;
        while deficit > 0 {
            let best = (0..5)
                .max_by(|&a, &b| fractions[a].total_cmp(&fractions[b]))
                .expect("five slots");
            quantized[best] += 1;
            fractions[best] = -1.0;
            deficit -= 1;
        }
        while deficit < 0 {
            let Some(worst) = (0..5)
                .filter(|&slot| quantized[slot] > 0)
                .min_by(|&a, &b| fractions[a].total_cmp(&fractions[b]))
            else {
                break;
            };
            quantized[worst] -= 1;
            fractions[worst] = 2.0;
            deficit += 1;
        }
        NativeUnknownRoomOdds {
            probabilities: quantized,
            blacklist_mask,
        }
    }

    pub fn native_map_winged_reachable(&self, index: usize) -> bool {
        if self.visited_points.is_empty() || !self.winged_boots_free_travel() {
            return false;
        }
        let Some(map) = self.visible_map() else {
            return false;
        };
        let Some(point) = map.points.get(index) else {
            return false;
        };
        point.coord.row == map.points[self.current_point as usize].coord.row + 1
            && !map.points[self.current_point as usize]
                .children
                .contains(&(index as u8))
    }

    pub fn native_event_struct_refs(&self) -> Vec<NativeEventStructRef> {
        let Some(event) = &self.current_event else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (option_index, option) in event.options.iter().enumerate() {
            let mut add = |role, relic| {
                out.push(NativeEventStructRef {
                    option_index,
                    role,
                    relic,
                })
            };
            match event.id {
                EventId::RelicTrader => {
                    let slot = match option.option_id.id {
                        EventOptionId::RelicTraderInitialTop => Some(0),
                        EventOptionId::RelicTraderInitialMiddle => Some(1),
                        EventOptionId::RelicTraderInitialBottom => Some(2),
                        _ => None,
                    };
                    if let Some(slot) = slot {
                        if let Some(&relic_index) = event.ints.get(slot)
                            && let Some(relic) = self.run_ctx().relics.get(relic_index as usize)
                        {
                            add(6, relic.id);
                        }
                        if let Some(&relic) = event.relics.get(slot) {
                            add(7, relic);
                        }
                    }
                }
                EventId::WuppyInTrouble => {
                    if matches!(
                        option.option_id.id,
                        EventOptionId::WuppyInTroubleInitialHelpImmediately
                            | EventOptionId::WuppyInTroubleInitialBeCautious
                    ) {
                        add(7, RelicId::Wuppy);
                    }
                }
                EventId::TeaMaster => {
                    let relic = match option.option_id.id {
                        EventOptionId::TeaMasterInitialBoneTea => Some(RelicId::BoneTea),
                        EventOptionId::TeaMasterInitialEmberTea => Some(RelicId::EmberTea),
                        EventOptionId::TeaMasterInitialTeaOfDiscourtesy => {
                            Some(RelicId::TeaOfDiscourtesy)
                        }
                        _ => None,
                    };
                    if let Some(relic) = relic {
                        add(7, relic);
                    }
                }
                EventId::ThermaeNonupeipe => {
                    let relic = match option.option_id.id {
                        EventOptionId::ThermaeNonupeipeInitialDrinkWaters => {
                            event.relics.first().copied()
                        }
                        EventOptionId::ThermaeNonupeipeInitialThermalBaths => {
                            Some(RelicId::BathTowel)
                        }
                        EventOptionId::ThermaeNonupeipeInitialPrivateOasis => {
                            Some(RelicId::BathRobes)
                        }
                        _ => None,
                    };
                    if let Some(relic) = relic {
                        add(7, relic);
                    }
                }
                EventId::RanwidTheElder => {
                    if option.option_id.id == EventOptionId::RanwidTheElderInitialRelic
                        && let Some(relic) = event
                            .ints
                            .get(1)
                            .and_then(|&index| self.run_ctx().relics.get(index as usize))
                    {
                        add(6, relic.id);
                    }
                }
                _ => {}
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tutorial_unknown_odds_and_shop_blacklist_are_observable() {
        let run = RunManager::new(4966, RunOptions::default());
        let first = run.native_unknown_room_odds(false, false);
        assert_eq!(first.probabilities, [0, 0, 0, 0, 10000]);
        let mut later = run.clone();
        later.options.number_of_runs = VETERAN_NUMBER_OF_RUNS;
        later
            .run_ctx_mut()
            .relics
            .push(Relic::new(RelicId::JuzuBracelet));
        let odds = later.native_unknown_room_odds(true, false);
        assert_eq!(odds.probabilities, [0, 0, 200, 0, 9800]);
        assert_eq!(odds.blacklist_mask, 1);
    }

    #[test]
    fn non_tutorial_unknown_odds_match_the_recorded_public_row() {
        let mut run = RunManager::new(4966, RunOptions::default());
        run.options.number_of_runs = VETERAN_NUMBER_OF_RUNS;
        assert_eq!(
            run.native_unknown_room_odds(false, false).probabilities,
            [1000, 0, 200, 300, 8500]
        );
    }

    #[test]
    fn public_run_reads_real_removal_count_and_price_modifiers() {
        let mut run = RunManager::new(4966, RunOptions::default());
        let initial = run.native_public_run();
        assert_eq!(
            (initial.removals_used, initial.next_removal_price),
            (0, 100)
        );
        assert_eq!(initial.act_weak_pool_len, 3);
        run.run_ctx_mut()
            .relics
            .push(Relic::new(RelicId::MembershipCard));
        assert_eq!(run.native_public_run().next_removal_price, 50);
    }

    #[test]
    fn wuppy_struct_refs_are_public_for_both_relic_choices() {
        let mut run = RunManager::new(42, RunOptions::default());
        run.current_event =
            Some(crate::run::events::initialize(EventId::WuppyInTrouble, 7, 0, 0, 80, 80).unwrap());
        let refs = run.native_event_struct_refs();
        assert_eq!(refs.len(), 2);
        assert!(
            refs.iter()
                .all(|reference| reference.relic == RelicId::Wuppy && reference.role == 7)
        );
        assert_eq!((refs[0].option_index, refs[1].option_index), (0, 1));
    }
}
