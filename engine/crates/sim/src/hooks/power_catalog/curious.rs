use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    card_cost: Some(|combat, p, owner, k, cost, late| {
        let card_owner = combat.cards[k as usize].owner;
        let card_type = combat.cards[k as usize].card_type;
        let amount = combat.powers[p as usize].amount;
        if !late && card_owner == owner && card_type == CardType::Power && cost > 0 { Some((cost - amount).max(0)) } else { None }
    }),
    ..DEFAULT
};
