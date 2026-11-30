use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        // Models/Relics/RoyalPoison.cs:18: only Owner's first turn,
        // not the shared round (extra turns must not repeat the damage).
        Hook::AfterPlayerTurnStart if combat.players[owner].turn_number <= 1 => {
            let damage = combat.calculate_damage(4, None, owner, Props::UNBLOCKABLE.or(Props::UNPOWERED));
            combat.apply_damage(owner, damage, Props::UNBLOCKABLE.or(Props::UNPOWERED), None);
        },
        _ => {},
    },
    ..DEFAULT
};
