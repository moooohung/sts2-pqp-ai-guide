use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    base_room: Some(|c, r| {
        // MawBank.AfterRoomEntered: BaseRoom == room and !HasItemBeenBought.
        // This entry point is only for the base room, never a nested room.
        if !c.run.relics[r].flag1 && c.relic_enabled(r) {
            c.change_player_gold(c.run.relics[r].owner, 12);
        }
    }),
    ..DEFAULT
};
