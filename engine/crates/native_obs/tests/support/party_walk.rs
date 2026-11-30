use sts2_sim::run::{Coord, mp::{Character, MpPhase, MpRun, PlayerSpec}};
use sts2_sim::tables::MapPointType;

pub fn starting_event_and_combat(characters: &[Character], mut visit: impl FnMut(&MpRun)) {
    let specs: Vec<_> = characters.iter().enumerate().map(|(i, &character)| PlayerSpec {
        net_id: 701 + 19 * i as u64, character,
    }).collect();
    let mut run = MpRun::new("TEAM-OBS-V2", &specs, 10).unwrap();
    visit(&run);
    // Fix the room type; the map, encounter, draw and private inventories still come from the seed.
    run.phase = MpPhase::Map;
    let (x, y) = run.world.run.coord.unwrap();
    let child = run.world.map.point(Coord::new(x, y)).unwrap().children[0] as usize;
    run.world.map.points[child].point_type = MapPointType::Monster;
    let coord = run.world.map.points[child].coord;
    for (i, spec) in specs.iter().enumerate() { run.vote(spec.net_id, i, coord).unwrap(); }
    assert_eq!(run.phase, MpPhase::Combat);
    visit(&run);
}
