use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterCardPlayed => {
            // GamePiece.AfterCardPlayed: only Owner's powers, in progress.
            if let Ev::Card(k) = ev
                && !combat.is_over
                && combat.cards[k as usize].owner == owner
                && combat.cards[k as usize].card_type == CardType::Power
            {
                combat.draw_cards(owner, 1, false);
            }
        },
        _ => {},
    },
    ..DEFAULT
};
