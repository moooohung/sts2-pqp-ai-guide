#![cfg(feature = "native")]

use sha2::{Digest, Sha256};
use sts2_vecenv::{StepResults, VecEnv};
use sts2_wire::{CANDIDATES, WireBatch};

// Hash the complete caller-visible buffers, including f32 bit patterns and lane order.
fn wire_bytes(w: &WireBatch, bytes: &mut Vec<u8>) {
    macro_rules! fields {
        ($($field:ident),+) => { $(for x in &w.$field { bytes.extend(x.to_le_bytes()); })+ };
    }
    fields!(state_kind, state_tokens, state_values, state_scales, state_tail, state_mask, boss,
        cand_kind, cand_tokens, cand_values, cand_scales, cand_tail, choice, model_mask,
        source_applicable, target_applicable, source_known, target_known, source_bits, target_bits);
    bytes.extend(w.legal.iter().copied().map(u8::from));
}

#[test]
fn seeded_native_rollout_matches_frozen_bytes() {
    const LANES: usize = 3;
    let mut env: VecEnv = VecEnv::new(LANES, 2, 3_000_040, false).unwrap();
    let mut wire = WireBatch::zeroed(LANES);
    let mut out = StepResults::new(LANES);
    env.reset(&mut wire).unwrap();
    let mut digest = Sha256::new();
    let mut bytes = Vec::new();
    wire_bytes(&wire, &mut bytes);
    digest.update(&bytes);
    for turn in 0..16 {
        let actions: Vec<_> = wire.model_mask.chunks_exact(CANDIDATES).enumerate().map(|(i, mask)| {
            // Staggered and simultaneous refusals make replacement seed order observable.
            if turn == 5 + i || turn == 12 { -1 }
            else { mask.iter().position(|&legal| legal == 1).unwrap() as i32 }
        }).collect();
        let refused = env.step(&actions, &mut wire, &mut out).unwrap();
        bytes.clear();
        wire_bytes(&wire, &mut bytes);
        bytes.extend((refused as u64).to_le_bytes());
        for i in 0..LANES {
            bytes.extend(out.reward[i].to_le_bytes());
            bytes.extend([out.done[i] as u8, out.terminated[i] as u8, out.truncated[i] as u8]);
            bytes.extend(out.refusal[i].to_le_bytes());
            bytes.extend(out.episode_return[i].to_le_bytes());
            bytes.extend(out.episode_len[i].to_le_bytes());
            bytes.extend(out.episode_seed[i].to_le_bytes());
        }
        for refusal in env.refusals.drain(..) { bytes.extend(refusal.fixture_json().as_bytes()); }
        digest.update(&bytes);
    }
    let actual: String = digest.finalize().iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(actual, "e74ace7c61501aa1d7312af420101e5e32ff095c67c4f47150fcea976692f997");
}
