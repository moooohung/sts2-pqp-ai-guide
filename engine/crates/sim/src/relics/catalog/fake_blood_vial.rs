use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        // FakeBloodVial.cs:19-23 guards player == Owner (dispatch) and
        // Owner.PlayerCombatState.TurnNumber <= 1, not shared round.
        // Frozen r7 relics/shop_event.py:1646 FakeBloodVial instead checks
        // round_number == 1, so same-round extra turns deliberately differ.
        Hook::AfterPlayerTurnStartLate if combat.players[owner].turn_number <= 1 => {
            combat.heal(owner, 1);
        },
        _ => {},
    },
    ..DEFAULT
};
