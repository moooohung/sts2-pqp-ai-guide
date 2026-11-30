use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // c2: powers/card_play_effects.py FreePowerPower
    card_cost: Some(|combat, p, owner, k, _, late| {
        let card_owner = combat.cards[k as usize].owner;
        let card_type = combat.cards[k as usize].card_type;
        let amount = combat.powers[p as usize].amount;
        if late && amount > 0 && card_owner == owner && card_type == CardType::Power && (combat.players[owner].hand.contains(&k) || combat.players[owner].play.contains(&k)) { Some(0) } else { None }
    }),
    ..DEFAULT
};
