use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::BeforeCardPlayed => {
            // IntimidatingHelmet.cs BeforeCardPlayed: Owner's card whose CardPlay
            // EnergyValue is at least 2, so an autoplayed 2-cost card counts too.
            if let Ev::Card(k) = ev
                && combat.cards[k as usize].owner == owner
                && combat.play_energy_value(k).is_some_and(|v| v >= 2)
            {
                combat.relic_gain_block_for_owner(owner, 4);
            }
        },
        _ => {},
    },
    ..DEFAULT
};
