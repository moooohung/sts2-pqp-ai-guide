use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    untargeted_add: Some(|c, p, owner, _, card| {
        if c.cards[card as usize].owner == owner && !c.cards[card as usize].x_cost
            && c.modified_card_cost(owner, card) == 0 { c.powers[p as usize].amount } else { 0 }
    }),
    damage_additive: Some(|c, p, owner, _, _, props, source, preview, fault| {
        let hit = props.is_powered_attack() && source.is_some_and(|k| {
            let card = &c.cards[k as usize];
            // Osty can be the dealer. Qualify the card by its owner and its actual play cost.
            card.owner == owner && !card.x_cost && match c.pending_play.iter().rev().find(|f| f.card == k) {
                Some(f) if !preview && f.is_auto => f.energy_value == 0,
                Some(_) if !preview => card.energy_spent == 0,
                _ => c.query_modified_card_cost(owner, k, fault) == 0,
            }
        });
        if hit { c.powers[p as usize].amount } else { 0 }
    }),
    ..DEFAULT
};
