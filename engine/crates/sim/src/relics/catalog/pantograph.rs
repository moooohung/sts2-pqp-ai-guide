use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // Models/Relics/Pantograph.cs:27 heals in BeforeCombatStart; its C#
    // AfterRoomEntered callback changes only visual status.
    mask: Mask::only(&[Hook::BeforeCombatStart]),
    event: |combat, _, owner, hook, _| match hook {
        Hook::BeforeCombatStart if combat.run.room_type == RoomType::Boss && combat.cr(owner).is_alive() => {
            // Models/Relics/Pantograph.cs:27: living Owner only in boss room.
            combat.heal(owner, 25);
        },
        _ => {},
    },
    ..DEFAULT
};
