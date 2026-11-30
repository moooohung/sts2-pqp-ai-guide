use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // Models/Relics/VitruvianMinion.cs:34: source owner, not recipient.
    block_multiplicative: |combat, _, owner, _, card| if combat.relic_owned_minion_card(owner, card) { 2.0 } else { 1.0 },
    // Models/Relics/VitruvianMinion.cs:17: source tag and owner only.
    damage_multiplicative: |combat, _, owner, _, _, _, card| if combat.relic_owned_minion_card(owner, card) { 2.0 } else { 1.0 },
    ..DEFAULT
};
