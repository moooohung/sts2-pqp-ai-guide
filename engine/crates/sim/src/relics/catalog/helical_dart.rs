use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterCardPlayed => {
            // HelicalDart.AfterCardPlayed checks the Shiv TAG, not the ID.
            if let Ev::Card(k) = ev && combat.cards[k as usize].owner == owner
                && combat.cards[k as usize].has_tag(CardTag::Shiv)
            {
                combat.apply_relic_power(owner, PowerId::HelicalDart, 1, Some(owner));
            }
        },
        _ => {},
    },
    ..DEFAULT
};
