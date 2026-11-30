use sts2_native_obs::{DecisionId, NativeEncoder, NativeObsV2, ObservationView};
use sts2_sim::run::{RunManager, RunOptions, RunPhase, mp::Character};

/// Visit the starting event, its menus, and the first combat in decision order.
pub fn through_first_combat(
    character: Character,
    mut encoder: NativeEncoder,
    mut visit: impl FnMut(&RunManager, ObservationView<'_>),
) {
    let seed = 202610290000;
    let options = RunOptions { ascension: 10, saved_wongo_points: Some(0), ..Default::default() };
    let mut run = RunManager::new_for_character(seed, options, character);
    let mut decision = DecisionId { episode: seed, generation: 0, actor: 0 };
    let mut obs = NativeObsV2::new();
    for _ in 0..32 {
        encoder.encode_solo(&run, decision, &mut obs).unwrap();
        let view = obs.view().unwrap();
        let slot = (0..view.candidate_len)
            .find(|&i| view.candidates.sampleable(i, view.candidate_len)).unwrap();
        visit(&run, view);
        if run.phase() == RunPhase::Combat { return; }
        encoder.dispatch_solo(&mut run, &mut decision, &mut obs, slot).unwrap();
    }
    panic!("{character}: first combat not reached");
}
