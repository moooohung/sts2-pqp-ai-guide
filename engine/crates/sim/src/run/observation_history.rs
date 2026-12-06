//! Read-only public win history for observation encoding.

use crate::tables::RoomType;

use super::RunManager;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ObservationWinHistory {
    pub combats_won: i32,
    pub elites_won: i32,
    pub bosses_won: i32,
    pub last_won_room_type: Option<RoomType>,
    pub last_won_total_floor: i32,
}

impl Default for ObservationWinHistory {
    fn default() -> Self {
        Self {
            combats_won: 0,
            elites_won: 0,
            bosses_won: 0,
            last_won_room_type: None,
            last_won_total_floor: -1,
        }
    }
}

impl ObservationWinHistory {
    pub(crate) fn note_win(&mut self, room_type: RoomType, total_floor: i32) {
        self.combats_won += 1;
        if room_type == RoomType::Elite {
            self.elites_won += 1;
        } else if room_type == RoomType::Boss {
            self.bosses_won += 1;
        }
        self.last_won_room_type = Some(room_type);
        self.last_won_total_floor = total_floor;
    }
}

impl RunManager {
    /// `EpisodeCounters` public history maintained from `CombatManager.CombatWon`.
    pub fn observation_win_history(&self) -> ObservationWinHistory {
        self.win_history
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::{RunOptions, mp::Character};

    #[test]
    fn event_combat_win_uses_combat_room_not_map_history() {
        let mut run = RunManager::new_debug_late_boss(
            4_100_000,
            RunOptions::default(),
            Character::Ironclad,
            1,
        )
        .unwrap();
        run.combat.as_mut().unwrap().run.room_type = RoomType::Event;
        run.debug_win_combat().unwrap();
        assert_eq!(
            run.observation_win_history(),
            ObservationWinHistory {
                combats_won: 1,
                elites_won: 0,
                bosses_won: 0,
                last_won_room_type: Some(RoomType::Event),
                last_won_total_floor: 2,
            }
        );
    }

    #[test]
    fn active_combat_is_excluded_until_its_win_is_recorded() {
        let mut run = RunManager::new_debug_late_boss(
            4_100_000,
            RunOptions::default(),
            Character::Ironclad,
            1,
        )
        .unwrap();
        assert_eq!(run.observation_win_history(), ObservationWinHistory::default());
        run.debug_win_combat().unwrap();
        assert_eq!(
            run.observation_win_history(),
            ObservationWinHistory {
                combats_won: 1,
                elites_won: 0,
                bosses_won: 1,
                last_won_room_type: Some(RoomType::Boss),
                last_won_total_floor: 2,
            }
        );
    }
}
