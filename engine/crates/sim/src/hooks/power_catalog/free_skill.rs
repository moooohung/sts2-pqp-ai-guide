use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // powers/card_play_effects.py:692-702
    before_card_played: Some(|combat, p, owner, k| {
        if combat.cards[k as usize].owner == owner
            && combat.cards[k as usize].card_type == CardType::Skill
            && combat.pw_amount(p) > 0
        {
            combat.set_recorded_power_amount(p,combat.powers[p as usize].amount-1);
            if combat.pw_amount(p) <= 0 {
                combat.remove_power(owner, p);
            }
        }
    }),
    // c1: powers/card_play_effects.py:684-690
    card_cost: Some(|combat, p, owner, k, _, late| {
        let card_owner = combat.cards[k as usize].owner;
        let card_type = combat.cards[k as usize].card_type;
        let amount = combat.powers[p as usize].amount;
        if late && amount > 0 && card_owner == owner && card_type == CardType::Skill { Some(0) } else { None }
    }),
    ..DEFAULT
};
