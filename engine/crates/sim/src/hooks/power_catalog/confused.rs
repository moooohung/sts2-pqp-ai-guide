use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // C# ConfusedPower.AfterCardDrawn / NextEnergyCost: canonical, not current cost.
    on_card_drawn: Some(|combat, _, owner, k| {
        let card = &combat.cards[k as usize];
        if card.owner == owner
            && card_info(card.id, false).is_some_and(|info| info.cost >= 0 || info.x_cost)
        {
            let cost = combat.run.rngs.combat_energy_costs.next_int(0, 3) as i32;
            // SetThisCombat appends an absolute modifier after earlier discounts.
            // Writing only Card.cost would leave the ordered cost model unchanged.
            combat.cards[k as usize].set_energy_cost(cost, crate::card::CostExpiry::Combat, false);
        }
    }),
    ..DEFAULT
};
