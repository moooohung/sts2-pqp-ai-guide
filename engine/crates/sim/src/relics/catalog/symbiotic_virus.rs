use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterSideTurnStart if ev.is_player_side() && combat.players[owner].turn_number <= 1 => {
            // Models/Relics/SymbioticVirus.cs:29: Owner's first turn.
            combat.channel_orb(owner, crate::orbs::OrbKind::Dark);
        },
        _ => {},
    },
    ..DEFAULT
};
