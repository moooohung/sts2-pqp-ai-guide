use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterSideTurnStart if ev.is_player_side() => {
            // Models/Relics/Sai.cs:19: participating Owner's unpowered block.
            combat.relic_gain_block_for_owner(owner, 7);
        },
        _ => {},
    },
    ..DEFAULT
};
