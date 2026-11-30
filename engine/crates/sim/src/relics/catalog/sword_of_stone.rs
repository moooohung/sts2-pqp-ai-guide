use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, _, hook, _| match hook {
        Hook::AfterCombatVictory => {
            // SwordOfStone.cs:40-50 uses room.RoomType. Frozen r7's
            // getattr(combat, "is_elite", False) never triggered. C# applies
            // to solo too: the fifth solo elite win now replaces the relic
            // with SwordOfJade, unlike frozen r7's inert counter.
            if combat.run.room_type == RoomType::Elite {
                combat.run.relics[r].counter += 1;
                if combat.run.relics[r].counter >= 5 {
                    combat.run.relics[r].id = RelicId::SwordOfJade;
                    combat.run.relics[r].counter = 0;
                    combat.run.relics[r].counter2 = 0;
                    combat.run.relics[r].counter3 = 0;
                    combat.run.relics[r].flag1 = false;
                    combat.run.relics[r].flag2 = false;
                    combat.run.relics[r].card = None;
                }
            }
        },
        _ => {},
    },
    ..DEFAULT
};
