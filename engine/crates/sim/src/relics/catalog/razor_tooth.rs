use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterCardPlayed => {
            // RazorTooth.cs AfterCardPlayed: Owner's upgradable Attack/Skill,
            // including a terminal play (no IsInProgress guard in C#).
            if let Ev::Card(k) = ev
                && combat.cards[k as usize].owner == owner
                && matches!(combat.cards[k as usize].card_type, CardType::Attack | CardType::Skill)
                && !combat.cards[k as usize].upgraded
                && card_info(combat.cards[k as usize].id, true).is_some_and(|info| info.upgraded)
            {
                combat.relic_upgrade_card(k);
            }
        },
        _ => {},
    },
    ..DEFAULT
};
