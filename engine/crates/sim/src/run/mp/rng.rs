use crate::rng::{Rng, deterministic_hash64};

/// RunRngSet(string): legacy prefix applies only to shared/event seeds.
/// Player.InitializeSeed still hashes the original string independently.
pub(super) fn decoded_run_seed(seed: &str) -> u64 {
    if let Some(legacy) = seed.strip_prefix("old") {
        crate::rng::deterministic_hash_code_old(legacy) as u32 as u64
    } else {
        deterministic_hash64(seed)
    }
}

/// Player.cs:239 + Random/PlayerRngSet.cs:13-35. Slot, NOT network ID,
/// offsets the seed. The run's shared RNGs do not belong in this object.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerRngs {
    pub seed: u64,
    pub rewards: Rng,
    pub shops: Rng,
    pub transformations: Rng,
    pub non_combat_generation: Rng,
}

impl PlayerRngs {
    pub fn new(run_seed: &str, slot: usize) -> Self {
        Self::from_numeric_seed(deterministic_hash64(run_seed), slot)
    }

    /// Player.InitializeSeed (Player.cs:239): derived seed plus roster slot.
    pub fn from_numeric_seed(run_seed: u64, slot: usize) -> Self {
        let seed = run_seed.wrapping_add(slot as u64);
        Self {
            seed,
            rewards: Rng::named(seed, "rewards"),
            shops: Rng::named(seed, "shops"),
            transformations: Rng::named(seed, "transformations"),
            non_combat_generation: Rng::named(seed, "non_combat_generation"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::PlayerRngs;

    #[test]
    fn noncombat_generation_is_owner_indexed_and_independent() {
        // Player.InitializeSeed + PlayerRngSet.CreateRng; no network-ID mixin.
        let mut owner = PlayerRngs::from_numeric_seed(113, 2);
        let untouched = owner.clone();
        let other = PlayerRngs::from_numeric_seed(113, 1);
        owner.non_combat_generation.next_unsigned_long_raw();
        assert_eq!(owner.seed, 115);
        assert_eq!(owner.non_combat_generation.counter, 1);
        assert_eq!(owner.rewards, untouched.rewards);
        assert_eq!(owner.shops, untouched.shops);
        assert_eq!(owner.transformations, untouched.transformations);
        assert_ne!(owner.non_combat_generation.seed, other.non_combat_generation.seed);
        assert_eq!(other.non_combat_generation.counter, 0);
    }
}
