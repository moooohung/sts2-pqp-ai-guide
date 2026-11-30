use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        // VexingPuzzlebox.cs AfterPlayerTurnStart: player == Owner (dispatch
        // guard above), Owner TurnNumber == 1, Owner's unlocked character pool.
        Hook::AfterPlayerTurnStart if combat.players[owner].turn_number == 1 => {
            if let Some(&g) = combat.generate_unlocked_owner_cards(owner, None, 1).first() {
                combat.set_temporary_free_this_turn(g);
                combat.add_generated_card(g, PileKind::Hand, PilePos::Bottom, true);
            }
        },
        _ => {},
    },
    ..DEFAULT
};
