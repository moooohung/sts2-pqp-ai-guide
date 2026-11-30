use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // powers/remaining_b.py:985-993
    after_card_played: Some(|combat, _, owner, k| {
        if combat.cards[k as usize].owner == owner && combat.cards[k as usize].card_type == CardType::Skill {
            combat.cards[k as usize].keywords |= KW_SLY;
        }
    }),
    ..DEFAULT
};
