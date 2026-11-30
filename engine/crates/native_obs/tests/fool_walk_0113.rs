//! E regression: a Fool card played by a non-Fool owner in a team without a Fool seat.
//! Seed 203407030012 is D's merchant-walk seed search (`tests/phases.rs`
//! `seeded_merchant_run(seed, 12, true)`) that stopped at "Fool owner card pool missing"
//! (Blot Out the Sky, BlotOutTheSky.cs: Owner.Character.CardPool has no Shoot card).
//! The walk below draws the same choices as that search; its merchant-pickup checks
//! only read state, so they are left out.
use sts2_native_obs::*;
use sts2_sim::run::mp::{Character, MpRun, PlayerSpec};

#[test]
fn defect_necrobinder_walk_seed_203407030012_completes_past_non_fool_blot_out_the_sky() {
    let (seed, scenario) = (203407030012u64, 12usize);
    let characters = [Character::Ironclad, Character::Silent, Character::Defect,
        Character::Necrobinder, Character::Regent];
    let seats = 2 + scenario % 3;
    let specs: Vec<_> = (0..seats).map(|s| PlayerSpec { net_id: 101 + s as u64 * 17,
        character: characters[(scenario + s) % 5] }).collect();
    let mut run = MpRun::new(&seed.to_string(), &specs, if scenario % 2 == 0 { 0 } else { 10 }).unwrap();
    let mut encoder = NativeEncoder::new(); let mut obs = NativeObsV1::new();
    let mut current = DecisionId { episode: seed, generation: 0, actor: 0 };
    let mut rng = seed ^ 0xd1b54a32d192ed03;
    let mut completed = false;
    for tick in 0..20_000 {
        NativeEncoder::advance_multiplayer(&mut run, &mut current).unwrap();
        let seat = tick % seats; current.actor = seat as u8; let net = specs[seat].net_id;
        encoder.encode_multiplayer(&run, current, net, &mut obs).unwrap();
        let view = obs.view().unwrap();
        if view.status == DecisionStatus::Terminal { completed = true; break; }
        if view.status == DecisionStatus::Waiting { continue; }
        rng ^= rng << 13; rng ^= rng >> 7; rng ^= rng << 17;
        let mut pool: Vec<(usize, Option<u32>)> = Vec::new();
        for i in (0..view.candidate_len).filter(|&i| view.candidates.sampleable(i, view.candidate_len)
            && !original_fault_candidate(&view, i)) {
            match obs.binding(i, current, net).unwrap().command {
                Command::MpTakeGold { .. } => {}
                Command::MpOpenCardReward => pool.extend((0..run.rewards.as_ref().unwrap()[seat].cards.len())
                    .map(|card| (i, Some(card as u32)))),
                _ => pool.push((i, None)),
            }
        }
        let relics: Vec<_> = pool.iter().copied().filter(|&(i, _)| matches!(obs.binding(i, current, net).unwrap().command,
            Command::MpMerchant(MerchantCommand::BuyRelic { .. }))).collect();
        if !relics.is_empty() { pool = relics; }
        let (index, pick) = pool[rng as usize % pool.len()];
        encoder.dispatch_multiplayer_journal(&mut run, &mut current, net, &mut obs, index).unwrap();
        if let Some(card) = pick {
            current.actor = seat as u8;
            encoder.encode_multiplayer(&run, current, net, &mut obs).unwrap();
            let take = (0..obs.view().unwrap().candidate_len).find(|&i| obs.binding(i, current, net).unwrap().command
                == Command::MpTakeCard { index: card }).expect("card screen pick");
            encoder.dispatch_multiplayer_journal(&mut run, &mut current, net, &mut obs, take).unwrap();
        }
    }
    assert!(completed, "{seed}: run did not complete");
}
