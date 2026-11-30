use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterCardPlayed => {
            // Models/Relics/IvoryTile.cs AfterCardPlayed reads CardPlay's
            // immutable Resources.EnergyValue, not modified X effect value.
            if let Ev::Card(k) = ev && combat.cards[k as usize].owner == owner
                && combat.play_energy_value(k).is_some_and(|v| v >= 3) {
                combat.relic_gain_energy_for_owner(owner, 1);
            }
        },
        _ => {},
    },
    ..DEFAULT
};
