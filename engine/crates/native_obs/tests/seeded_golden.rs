//! Pre-refactor fdb59859 reference. Hash the published columns, not Debug or struct padding.
use sha2::{Digest, Sha256};
use sts2_native_obs::{reward::{Contract, Outcome, Reward, State}, *};
use sts2_sim::run::mp::{Character, MpPhase};

#[path = "support/solo_walk.rs"]
mod solo_walk;
#[path = "support/party_walk.rs"]
mod party_walk;

macro_rules! le {
    ($hash:expr; $($n:expr),+ $(,)?) => { $( $hash.update(($n).to_le_bytes()); )+ };
}

fn features(hash: &mut Sha256, model: ContentId, detail: &[ContentId; ID_LANES],
    flags: KnownFlags, numbers: Numbers) {
    for id in std::iter::once(&model).chain(detail) {
        le!(hash; id.namespace as u16, id.value);
    }
    le!(hash; flags.value, flags.present, numbers.integer_present, numbers.float_present);
    for value in numbers.integers { le!(hash; value); }
    for value in numbers.floats { le!(hash; value); }
}

fn row(hash: &mut Sha256, row: Row) {
    le!(hash; row.kind as u16, row.owner.0, row.parent.0, row.legacy_role as u8, row.multiplicity);
    features(hash, row.model, &row.detail, row.flags, row.numbers);
}

fn edges(hash: &mut Sha256, edges: &[Edge]) {
    le!(hash; edges.len() as u64);
    for edge in edges { le!(hash; edge.from.0, edge.to.0, edge.relation.wire_id()); }
}

fn observation(hash: &mut Sha256, view: ObservationView<'_>) {
    let ObservationView { identity, decision, scope, status, state_len, candidate_len,
        rows: r, candidates: c, edges: graph, streamed_piles: stream, legacy } = view;
    assert!(legacy.is_none() && c.legacy_source.is_none() && c.legacy_target.is_none());
    le!(hash; identity.version);
    hash.update(identity.schema);
    hash.update(identity.content);
    hash.update(match scope { DecisionScope::Seat(seat) => [0, seat], DecisionScope::TeamCombat => [1, 0] });
    le!(hash; decision.episode, decision.generation, decision.actor, status as u8, state_len as u64);
    for i in 0..state_len {
        row(hash, Row { kind: r.kind[i], model: r.model[i], detail: r.detail[i],
            owner: r.owner[i], parent: r.parent[i], legacy_role: r.legacy_role[i], multiplicity: r.multiplicity[i],
            flags: KnownFlags { value: r.flags[i], present: r.flags_present[i] },
            numbers: Numbers { integers: r.integers[i], floats: r.floats[i],
                integer_present: r.integer_present[i], float_present: r.float_present[i] } });
    }
    le!(hash; candidate_len as u64);
    for i in 0..candidate_len {
        le!(hash; c.action[i] as u16, c.source[i].0, c.target[i].0, c.actor[i]);
        features(hash, c.model[i], &c.detail[i], KnownFlags { value: c.flags[i], present: c.flags_present[i] },
            Numbers { integers: c.integers[i], floats: c.floats[i],
                integer_present: c.integer_present[i], float_present: c.float_present[i] });
    }
    for mask in [c.candidate_present, c.legal] {
        le!(hash; mask.len() as u64);
        for word in mask { le!(hash; word); }
    }
    edges(hash, graph);
    le!(hash; stream.groups.len() as u64);
    for span in stream.groups {
        le!(hash; span.pile.0, span.row_start as u64, span.row_len as u64,
            span.edge_start as u64, span.edge_len as u64, span.multiplicity);
    }
    le!(hash; stream.rows.len() as u64);
    for &item in stream.rows { row(hash, item); }
    edges(hash, stream.edges);
}

fn reward(hash: &mut Sha256, before: State, after: State) {
    for seat in 0..after.seats { le!(hash; after.phi(seat)); }
    for contract in [Contract::R7PotentialV1, Contract::R7TerminalDepthV1, Contract::R7TerminalDepthMenuCostV1] {
        let reward = Reward { contract, shaping_gamma: 1.0 };
        for outcome in [None, Some(Outcome::Won), Some(Outcome::Death), Some(Outcome::Failure)] {
            let step = reward.transition_outcome(&before, &after, outcome);
            for value in step.seat_rewards { le!(hash; value); }
            le!(hash; step.team_reward);
        }
    }
}

fn hex(hash: Sha256) -> String { hash.finalize().iter().map(|n| format!("{n:02x}")).collect() }

fn vocabulary() -> String {
    let mut hash = Sha256::new();
    for registry in REGISTRIES {
        le!(hash; registry.namespace as u16, registry.count as u64, registry.embedding_width as u64);
        hash.update(registry.name.as_bytes());
        for (i, &name) in registry.names.iter().enumerate() {
            let id = ContentId::from_index(registry.namespace, i).unwrap();
            le!(hash; id.namespace as u16, id.value, name.len() as u64);
            hash.update(name.as_bytes());
        }
    }
    hex(hash)
}

fn party(characters: &[Character]) -> (String, String) {
    let mut encoder = NativeEncoder::new();
    let mut obs = NativeObsV2::new();
    let mut hash = Sha256::new();
    let mut rewards = Sha256::new();
    let mut before = None;
    party_walk::starting_event_and_combat(characters, |run| {
        let generation = u64::from(run.phase == MpPhase::Combat);
        for (i, spec) in run.roster.players().iter().enumerate() {
            let decision = DecisionId { episode: 7, generation, actor: i as u8 };
            encoder.encode_multiplayer(run, decision, spec.net_id, &mut obs).unwrap();
            observation(&mut hash, obs.view().unwrap());
        }
        let state = State::party(run);
        if let Some(start) = before {
            let mut team = TeamObsV2::new();
            encoder.encode_team(run, DecisionId { episode: 7, generation, actor: 0 }, &mut obs, &mut team).unwrap();
            observation(&mut hash, team.view().unwrap());
            reward(&mut rewards, start, state);
        }
        before = Some(state);
    });
    (hex(hash), hex(rewards))
}

#[test]
fn seeded_observation_reward_and_vocabulary_bytes() {
    use Character::*;
    let mut actual = vec![format!("vocabulary {}", vocabulary())];
    for character in Character::ALL {
        let mut rewards = Sha256::new();
        let mut fields = Vec::new();
        for compatibility in [false, true] {
            let encoder = if compatibility { NativeEncoder::v1_compatibility() } else { NativeEncoder::new() };
            let mut hash = Sha256::new();
            let mut prev = None;
            solo_walk::through_first_combat(character, encoder, |run, view| {
                observation(&mut hash, view);
                if !compatibility {
                    let state = State::solo(run);
                    reward(&mut rewards, prev.unwrap_or(state), state);
                    prev = Some(state);
                }
            });
            fields.push(hex(hash));
        }
        actual.push(format!("{character} {} {}", fields.join(" "), hex(rewards)));
    }
    for team in [&[Ironclad, Fool][..], &[Silent, Necrobinder, Regent], &[Defect, Ironclad, Silent, Fool]] {
        let (obs, rewards) = party(team);
        actual.push(format!("party{} {obs} {rewards}", team.len()));
    }
    let expected: Vec<_> = include_str!("fixtures/seeded_observations.sha256").lines().collect();
    assert_eq!(actual, expected);
}
