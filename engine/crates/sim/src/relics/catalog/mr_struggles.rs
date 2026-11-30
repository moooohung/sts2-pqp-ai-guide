use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        Hook::AfterPlayerTurnStart => {
            // MrStruggles.AfterPlayerTurnStart: player == Owner (dispatch
            // guard), Owner.PlayerCombatState.TurnNumber, not global round.
            // r7 sts2_env/relics/shop_event.py:2361-2374 instead uses
            // combat.round_number; extra turns deliberately follow C#.
            combat.relic_damage_all_enemies_for_player(owner, combat.players[owner].turn_number);
        },
        _ => {},
    },
    ..DEFAULT
};
