use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        Hook::BeforeCombatStart if combat.run.room_type == RoomType::Elite => {
            // Models/Relics/SlingOfCourage.cs:21 AfterRoomEntered: Owner.Creature.
            combat.apply_relic_power(owner, PowerId::Strength, 2, Some(owner));
        },
        _ => {},
    },
    ..DEFAULT
};
