//! Entry points for event relics called outside ordinary fire-and-forget hooks.
use super::{catalog, Combat, KRef};
pub(crate) use catalog::initialize_wuppy;

pub(crate) fn hit_count(c: &Combat, index: usize, source: Option<KRef>, count: i32) -> i32 {
    (catalog::get(c.run.relics[index].id).hit_count)(c, index, source, count)
}

#[cfg(test)]
mod tests {
    use crate::{combat::Combat, relic::Relic, rng::Rng, run::{RunManager, RunOptions}, tables::{RelicId, RoomType}};

    #[test]
    fn bath_robes_keeps_the_boss_room_it_was_used_in() {
        // BathRobes.cs:44-54: the first boss combat heals and sets WasUsed, whose setter
        // disables the relic in that room only; a later boss room neither heals nor moves it.
        let mut run = RunManager::new(7, RunOptions::default()).run_ctx().clone();
        run.relics = vec![Relic::new(RelicId::BathRobes)];
        run.room_type = RoomType::Boss;
        for (floor, heals) in [(16, true), (17, false)] {
            run.total_floor = floor;
            run.hp = 10;
            let mut c = Combat::new(run.clone(), 1);
            c.setup_encounter("CORPSE_SLUGS_NORMAL", &mut Rng::new(7));
            c.start_combat();
            assert_eq!(c.cr(0).hp == c.cr(0).max_hp, heals, "floor {floor}");
            assert!(c.run.relics[0].flag1);
            assert_eq!(c.run.relics[0].counter, 16, "floor {floor}");
            run.relics = c.run.relics.clone();
        }
    }
}
