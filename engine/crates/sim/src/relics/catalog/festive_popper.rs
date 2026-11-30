use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        // FestivePopper.cs AfterPlayerTurnStart: starting player == Owner
        // (dispatch guard), Owner.PlayerCombatState.TurnNumber == 1.
        Hook::AfterPlayerTurnStart if combat.players[owner].turn_number == 1 => {
            combat.relic_damage_all_enemies_for_player(owner, 9);
        },
        _ => {},
    },
    ..DEFAULT
};
