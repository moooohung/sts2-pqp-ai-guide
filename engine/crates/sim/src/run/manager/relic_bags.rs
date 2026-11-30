//! Floor eligibility, pruning and draws from the player and shared relic bags.

use super::*;
use crate::run::events;

impl RunManager {
    pub(super) fn player_bag_relic_allowed(&self, id: RelicId) -> bool {
        if id == RelicId::LastingCandy && self.character == Character::Ironclad
            && self.options.number_of_runs == 0 { return false; }
        Self::relic_allowed_at_floor(id, self.run_ctx().total_floor, false)
    }

    pub(in crate::run) fn relic_allowed_at_floor(id: RelicId, total_floor: i32, multiplayer: bool) -> bool {
        // RelicModel.cs:406-410 and the corresponding relic IsAllowed overrides.
        let late_excluded = [
            "AMETHYST_AUBERGINE", "BOOK_OF_FIVE_RINGS", "BOWLER_HAT", "DRAGON_FRUIT",
            "FROZEN_EGG", "GIRYA", "JUZU_BRACELET", "LASTING_CANDY", "LUCKY_FYSH",
            "MEAL_TICKET", "MOLTEN_EGG", "OLD_COIN", "PLANISPHERE", "SHOVEL",
            "TOXIC_EGG", "WHITE_BEAST_STATUE", "WHITE_STAR",
        ];
        total_floor < (if multiplayer { 38 } else { 41 })
            || !late_excluded.iter().any(|name| RelicId::from_name(name) == Some(id))
    }

    pub(super) fn prune_player_relic_bag(&mut self) {
        let disallowed: Vec<_> = self.relic_bags.player[0].iter().flatten().copied()
            .filter(|id| !self.player_bag_relic_allowed(*id)).collect();
        for bag in &mut self.relic_bags.player[0] {
            bag.retain(|id| !disallowed.contains(id));
        }
    }

    pub(super) fn remove_relic_from_bags(&mut self, id: RelicId) -> Result<(), &'static str> {
        self.relic_bags.remove_obtained(crate::combat::PLAYER as usize, id)
    }

    /// RelicFactory.PullNextRelicFromFront(Owner, Rng): rarity from the
    /// event's own instance stream, never PlayerRng.Rewards.
    pub(super) fn pull_event_relic(&mut self, rng: &mut Rng) -> RelicId {
        let rarity = events::relic_rarity(rng);
        self.pull_player_relic(Some(rarity), false)
    }

    pub(super) fn pull_player_relic(&mut self, rarity: Option<usize>, treasure: bool) -> RelicId {
        let target = rarity.unwrap_or_else(|| {
            let roll = if treasure {
                self.run_ctx_mut().rngs.treasure_room.next_float(1.0)
            } else {
                self.run_ctx_mut().rngs.rewards.next_float(1.0)
            };
            if roll < 0.5 {
                0
            } else if roll < 0.83_f32 as f64 {
                1
            } else {
                2
            }
        });
        // Same GetAvailableDeque logic as 1605d1a's MpWorld helper: prune
        // every rarity BEFORE escalation. Solo Player uses refresh=false
        // and never MoveToFallback, so there is no multiplayer fallback queue.
        self.prune_player_relic_bag();
        for idx in target..=2 {
            if let Some(id) = self.relic_bags.player[0][idx].first().copied() {
                self.relic_bags.player[0][idx].remove(0);
                for bag in &mut self.relic_bags.shared {
                    bag.retain(|x| *x != id);
                }
                return id;
            }
        }
        RelicId::Circlet
    }

    pub(super) fn pull_shared_treasure_relic(&mut self) -> RelicId {
        let roll = self.run_ctx_mut().rngs.treasure_room.next_float(1.0) as f32;
        let target = if roll < 0.5 {
            0
        } else if roll < 0.83 {
            1
        } else {
            2
        };
        let floor = self.run_ctx().total_floor;
        for bag in &mut self.relic_bags.shared {
            bag.retain(|id| Self::relic_allowed_at_floor(*id, floor, false));
        }
        for idx in target..=2 {
            if let Some(id) = self.relic_bags.shared[idx].first().copied() {
                self.relic_bags.shared[idx].remove(0);
                return id;
            }
        }
        RelicId::Circlet
    }
}
