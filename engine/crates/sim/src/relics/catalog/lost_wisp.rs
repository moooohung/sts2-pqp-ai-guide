use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterCardPlayed => {
            // LostWisp.AfterCardPlayed requires IsInProgress and Owner's Power.
            // r7 relics/shop_event.py:2281-2296 omits the in-progress check.
            if let Ev::Card(k) = ev
                && !combat.is_over
                && combat.cards[k as usize].owner == owner
                && combat.cards[k as usize].card_type == CardType::Power
            {
                combat.relic_damage_all_enemies_for_player(owner, 8);
            }
        },
        _ => {},
    },
    ..DEFAULT
};
