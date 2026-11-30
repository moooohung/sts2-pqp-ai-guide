use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::BeforeSideTurnStart if ev.is_player_side() && combat.players[owner].turn_number <= 1 => {
            // Models/Relics/CrackedCore.cs BeforeSideTurnStart.
            combat.channel_orb(owner, crate::orbs::OrbKind::Lightning);
        },
        _ => {},
    },
    ..DEFAULT
};
