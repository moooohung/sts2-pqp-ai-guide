use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterCardPlayed => {
            // DaughterOfTheWind.cs:18-24: only Owner's attacks, manual or auto.
            if let Ev::Card(k) = ev
                && combat.cards[k as usize].owner == owner
                && combat.cards[k as usize].card_type == CardType::Attack
            {
                combat.relic_gain_block_for_owner(owner, 1);
            }
        },
        _ => {},
    },
    ..DEFAULT
};
