use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterSideTurnStart if ev.is_player_side() && combat.players[owner].turn_number <= 1 => {
            // DiamondDiadem.cs:24-30 AfterSideTurnStart explicitly tests
            // Owner.PlayerCombatState.TurnNumber <= 1. Unlike frozen r7's
            // round-one guard, a later solo extra turn in round one must NOT
            // regrant block/Blur. Preserve the C# owner-turn test for solo too.
            combat.relic_gain_block_for_owner(owner, 20);
            combat.apply_relic_power(owner, PowerId::Blur, 1, Some(owner));
        },
        _ => {},
    },
    ..DEFAULT
};
