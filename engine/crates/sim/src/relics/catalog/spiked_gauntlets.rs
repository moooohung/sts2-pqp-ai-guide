use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // Models/Relics/SpikedGauntlets.cs:27: cost modifier only;
    // no independent ShouldPlay restriction after later overrides.
    energy_cost: |combat, _, owner, k, cost, late| if !late && combat.cards[k as usize].owner == owner && combat.cards[k as usize].card_type == CardType::Power && !combat.cards[k as usize].x_cost { cost + 1 } else { cost },
    // Models/Relics/SpikedGauntlets.cs:18: owner-only energy.
    max_energy: |_, _, _, energy| energy + 1,
    ..DEFAULT
};
