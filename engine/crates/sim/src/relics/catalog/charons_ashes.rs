use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterCardExhausted => {
            // CharonsAshes.cs AfterCardExhausted: card.Owner == Owner,
            // including ethereal exhausts, not another player's card.
            if let Ev::Card(k) = ev && combat.cards[k as usize].owner == owner {
                combat.relic_damage_all_enemies_for_player(owner, 3);
            }
        },
        _ => {},
    },
    ..DEFAULT
};
