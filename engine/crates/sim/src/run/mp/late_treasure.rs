use super::{Character, MpRoster, MpWorld};
use crate::tables::RelicId;

pub(super) fn relic_allowed(roster: &MpRoster, floor: i32, id: RelicId) -> bool {
    let first_ironclad_run = roster.players().iter().any(|player|
        player.character == Character::Ironclad && player.unlock_state.number_of_runs == 0);
    !matches!(id, RelicId::SilverCrucible | RelicId::WingedBoots)
        && !(id == RelicId::LastingCandy && first_ironclad_run)
        && super::super::manager::RunManager::relic_allowed_at_floor(id, floor, true)
}

impl MpWorld {
    pub(super) fn pull_shared_relic_from_front(&mut self, roster: &MpRoster, rarity: usize) -> RelicId {
        // RelicGrabBag.GetAvailableDeque prunes every rarity before escalating,
        // without touching the recipient bags or consuming another RNG draw.
        let floor = self.run.total_floor;
        for bag in &mut self.shared_bags { bag.retain(|id| relic_allowed(roster, floor, *id)); }
        // Refresh only the requested empty rarity, in original pool order;
        // neither shuffle nor the escalation buckets consume RNG here.
        if self.shared_bags[rarity].is_empty() {
            self.shared_bags[rarity] = self.original_shared_bags[rarity].iter().copied()
                .filter(|id| relic_allowed(roster, floor, *id)).collect();
        }
        (rarity..3).find(|&bucket| !self.shared_bags[bucket].is_empty())
            .map(|bucket| self.shared_bags[bucket].remove(0)).unwrap_or(RelicId::Circlet)
    }
}

#[cfg(test)]
mod tests {
    use crate::{run::mp::*, tables::RelicId};
    #[test]
    fn shared_multiplayer_bag_refreshes_in_pool_order_without_rng() {
        let specs = [PlayerSpec { net_id: 1, character: Character::Silent },
            PlayerSpec { net_id: 2, character: Character::Silent }];
        let mut run = MpRun::new("113", &specs, 0).unwrap();
        let original = run.world.original_shared_bags[0].clone();
        run.world.shared_bags[0].clear();
        let rng = run.world.run.rngs.up_front.clone();
        let first = run.world.pull_shared_relic_from_front(&run.roster, 0);
        assert_eq!(first, original[0]);
        assert_eq!(run.world.shared_bags[0], original[1..]);
        assert_eq!(run.world.run.rngs.up_front, rng);
    }

    #[test]
    fn late_treasure_prunes_all_shared_rarities_without_owner_rng_draws() {
        for floor in [37, 38, 50] {
            let specs = [PlayerSpec { net_id: 1, character: Character::Silent },
                PlayerSpec { net_id: 2, character: Character::Silent }];
            let mut run = MpRun::new("83003", &specs, 0).unwrap();
            run.world.run.total_floor = floor;
            run.world.shared_bags = [
                vec![RelicId::FrozenEgg, RelicId::Vajra],
                vec![RelicId::ToxicEgg, RelicId::Kunai],
                vec![RelicId::MoltenEgg, RelicId::Shuriken],
                vec![RelicId::FrozenEgg],
            ];
            let owner_rng: Vec<_> = run.roster.players().iter().map(|p| p.rngs.rewards.counter).collect();
            let rng = run.world.run.rngs.treasure_room.counter;
            run.enter_treasure().unwrap();
            assert_eq!(run.treasure_relics.len(), 2);
            assert_eq!(run.world.run.rngs.treasure_room.counter, rng + 2);
            if floor >= 38 {
                assert!(run.world.shared_bags.iter().flatten().chain(run.treasure_relics.iter())
                    .all(|id| !matches!(id, RelicId::FrozenEgg | RelicId::ToxicEgg | RelicId::MoltenEgg)));
            }
            for (seat, p) in run.roster.players().iter().enumerate() {
                assert_eq!(p.rngs.rewards.counter, owner_rng[seat]);
            }
        }
    }
}
