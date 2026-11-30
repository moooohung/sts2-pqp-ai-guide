use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    card_cost: Some(|combat, _, owner, k, _, late| {
        let card_owner = combat.cards[k as usize].owner;
        let card_type = combat.cards[k as usize].card_type;
        if late && card_owner == owner && card_type == CardType::Skill { Some(0) } else { None }
    }),
    modify_card_play_result: Some(|combat, _, owner, k, _, pile, pos| {
        let card_owner = combat.cards[k as usize].owner;
        let card_type = combat.cards[k as usize].card_type;
        if card_owner == owner && card_type == CardType::Skill {
            (PileKind::Exhaust, pos)
        } else {
            (pile, pos)
        }
    }),
    ..DEFAULT
};
