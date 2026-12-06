use super::RunManager;
use crate::run::Coord;
use crate::tables::RoomType;

pub struct ObservationMapState {
    pub visited: Vec<Coord>,
    pub current: Option<Coord>,
    pub resolved_rooms: Vec<(Coord, RoomType)>,
    pub reachable: Vec<Coord>,
}

impl RunManager {
    pub fn observation_map_state(&self, map_decision: bool) -> Option<ObservationMapState> {
        let map = self.visible_map()?;
        let visited: Vec<_> = self.visited_points.iter().map(|&i| map.points[i as usize].coord).collect();
        let current = self.observation_map_position().map(|(col, row)| Coord::new(col, row));
        let resolved_rooms = self.map_history[self.map_history.len() - visited.len()..]
            .iter()
            .zip(&visited)
            .map(|(entry, &coord)| (coord, entry.room_type))
            .collect();
        let mut reachable = Vec::new();
        if visited.is_empty() {
            reachable.push(map.points[map.start as usize].coord);
        } else {
            let last = *visited.last().unwrap();
            if map.second_boss.is_some_and(|second| last == map.points[map.boss as usize].coord) {
                reachable.push(map.points[map.second_boss.unwrap() as usize].coord);
            } else if last.row == map.map_length - 1 {
                reachable.push(map.points[map.boss as usize].coord);
            } else if let Some(point) = map.point(last) {
                if self.winged_boots_free_travel() {
                    let row = point.coord.row + 1;
                    reachable.extend(map.row_indices(row).into_iter().map(|i| map.points[i as usize].coord));
                } else {
                    reachable.extend(point.children.iter().map(|&i| map.points[i as usize].coord));
                }
            } else if map_decision {
                reachable.push(map.points[map.start as usize].coord);
            }
        }
        reachable.sort_by_key(|c| (c.row, c.col));
        reachable.dedup();
        Some(ObservationMapState { visited, current, resolved_rooms, reachable })
    }
}
