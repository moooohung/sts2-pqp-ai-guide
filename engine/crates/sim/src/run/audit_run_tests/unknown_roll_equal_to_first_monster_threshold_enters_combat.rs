use super::*;

#[test]
fn unknown_roll_equal_to_first_monster_threshold_enters_combat() {
    let mut run = RunManager::new(113, RunOptions { number_of_runs: 1, ..Default::default() });
    // xoshiro256** output 0x199999a000000000: exactly 0.1f after NextFloat.
    run.run_ctx_mut().rngs.unknown_map_point.inner.s = [1, 0xccd950c840000000, 2, 3];
    assert_eq!(run.resolve_unknown_room(false), RoomType::Monster);
}
