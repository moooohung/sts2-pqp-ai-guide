//! Bit-exact check of `sts2_sim::rng` against vectors exported from the frozen r7 rng.py
//! (tools/r7_rng_vectors.py).
use serde_json::Value;
use sts2_sim::rng::{deterministic_hash64, deterministic_hash_code_old, DotNetRandom};

fn vectors() -> Value {
    serde_json::from_str(include_str!("data/rng_vectors.json")).unwrap()
}

#[test]
fn name_hashes_match_r7() {
    let v = vectors();
    for (name, expected) in v["hash64"].as_object().unwrap() {
        let want: u64 = expected.as_str().unwrap().parse().unwrap();
        assert_eq!(deterministic_hash64(name), want, "hash64 {name:?}");
    }
    for (name, expected) in v["hash_old"].as_object().unwrap() {
        assert_eq!(deterministic_hash_code_old(name) as i64, expected.as_i64().unwrap(), "hash_old {name:?}");
    }
}

// Retired streams_match_r7: frozen Python output is not original-game evidence,
// and its shuffle10 schedule is the obsolete 0.111 parent-swap algorithm.
// Original a6cc282c stream states are asserted by original_0113_map_tests
// (120 seeds, all three acts) and original_0113_spoils_tests (empty shuffle).

#[test]
fn dotnet_random_matches_r7() {
    let v = vectors();
    for case in v["dotnet"].as_array().unwrap() {
        let mut d = DotNetRandom::new(case["seed"].as_i64().unwrap() as i32);
        for want in case["samples"].as_array().unwrap() {
            assert_eq!(d.internal_sample() as i64, want.as_i64().unwrap(), "dotnet seed {}", case["seed"]);
        }
    }
}
