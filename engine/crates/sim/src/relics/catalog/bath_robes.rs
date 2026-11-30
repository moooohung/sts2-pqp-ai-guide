use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |c, r, owner, hook, _| {
        if hook == Hook::BeforeCombatStart && !c.run.relics[r].flag1
            && !c.cr(owner).is_dead() && c.run.room_type == RoomType::Boss {
            c.heal(owner, c.cr(owner).max_hp - c.cr(owner).hp);
            // WasUsed disables the relic until AfterRoomEntered resets the status.
            c.run.relics[r].flag1 = true;
            c.run.relics[r].counter = c.run.total_floor;
        }
    },
    ..DEFAULT
};
