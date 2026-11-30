use sha2::{Digest, Sha256};
use sts2_native_obs::NativeEncoder;
use sts2_sim::{obs::*, run::{RunPhase, mp::{Character, MpPhase}}};

#[path = "support/solo_walk.rs"]
mod solo_walk;
#[path = "support/party_walk.rs"]
mod party_walk;

fn wire_bytes(write: impl FnOnce(&mut ObsBuffers<'_>) -> Result<(), ObsError>) -> String {
    macro_rules! column { ($n:expr) => { &mut vec![Default::default(); $n] }; }
    digest_written(write, &mut ObsBuffers::new(column!(STATE_CAPACITY), column!(STATE_CAPACITY*TOKEN_SLOTS),
        column!(STATE_CAPACITY*SCALAR_SLOTS), column!(STATE_CAPACITY*SCALAR_SLOTS),
        column!(STATE_CAPACITY*BOOLEAN_FEATURES), column!(STATE_CAPACITY),
        column!(CANDIDATE_CAPACITY), column!(CANDIDATE_CAPACITY*TOKEN_SLOTS),
        column!(CANDIDATE_CAPACITY*SCALAR_SLOTS), column!(CANDIDATE_CAPACITY*SCALAR_SLOTS),
        column!(CANDIDATE_CAPACITY*BOOLEAN_FEATURES), column!(CANDIDATE_CAPACITY),
        column!(CANDIDATE_CAPACITY), column!(CANDIDATE_CAPACITY), column!(CANDIDATE_CAPACITY),
        column!(CANDIDATE_CAPACITY), column!(CANDIDATE_CAPACITY), column!(SOURCE_LINK_BYTES),
        column!(SOURCE_LINK_BYTES), column!(CANDIDATE_CAPACITY), column!(BOSS_FEATURES)).unwrap())
}

// Same field order as WireBatch publication, including the unused rows and mask tails.
fn digest_written(write: impl FnOnce(&mut ObsBuffers<'_>) -> Result<(), ObsError>, b: &mut ObsBuffers<'_>) -> String {
    write(b).unwrap();
    let mut hash = Sha256::new();
    macro_rules! words { ($($name:ident),+) => { $( for x in b.$name.iter() { hash.update(x.to_le_bytes()); } )+ }; }
    words!(state_kind_ids, state_token_ids, state_numeric_values, state_numeric_scales, state_numeric_tail,
        state_mask, public_act1_boss, candidate_kind_ids, candidate_token_ids, candidate_numeric_values,
        candidate_numeric_scales, candidate_numeric_tail, choice_purpose_ids, model_mask, source_applicable,
        target_applicable, source_known, target_known, source_links_bits, target_links_bits);
    for &legal in b.legal_mask.iter() { hash.update([u8::from(legal)]); }
    hash.finalize().iter().map(|n| format!("{n:02x}")).collect()
}

#[test]
fn frozen_wire_including_padding_routes_and_masks() {
    let context = CombatObservationContext { public_act1_boss: [1., 0., 0., 0., 0., 0.], choice_prompt: "" };
    let mut rows = Vec::new();
    solo_walk::through_first_combat(Character::Ironclad, NativeEncoder::new(), |run, _| {
        if run.phase() == RunPhase::Combat {
            rows.push(wire_bytes(|b| run.clone().write_combat_observation(&context, b, &mut ActionSlots::new())));
        }
    });
    party_walk::starting_event_and_combat(&[Character::Ironclad, Character::Silent], |run| {
        for seat in 0..2 {
            rows.push(wire_bytes(|b| if run.phase == MpPhase::Combat {
                multiplayer::write_combat_perspective(run.combat().unwrap(), seat, &context, b, &mut ActionSlots::new())
            } else {
                mp_menu::write_mp_menu_perspective(run, seat, &context, b, &mut Vec::new())
            }));
        }
    });
    assert_eq!(rows, include_str!("fixtures/legacy_wire.sha256").lines().collect::<Vec<_>>());
}
