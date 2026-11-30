use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        Hook::BeforeHandDraw if combat.players[owner].turn_number == 1 => {
            // Models/Relics/RadiantPearl.cs:32: player == Owner (dispatch),
            // first Owner turn, including a late join, never a repeated extra turn.
            // Frozen r7 relics/shop_event.py:3079 instead checks
            // combat.round_number == 1, repeating on same-round extra turns.
            let _ = combat.create_card_in_pile_by_player(owner, CardId::Luminesce, false, PileKind::Hand, PilePos::Bottom);
        },
        _ => {},
    },
    ..DEFAULT
};
