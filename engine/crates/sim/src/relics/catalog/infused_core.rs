use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterSideTurnStart if ev.is_player_side() && combat.players[owner].turn_number <= 1 => {
            // Models/Relics/InfusedCore.cs AfterSideTurnStart: three Owner orbs.
            for _ in 0..3 { combat.channel_orb(owner, crate::orbs::OrbKind::Lightning); }
        },
        _ => {},
    },
    ..DEFAULT
};
