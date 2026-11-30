use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    damage_additive: Some(|combat, p, owner, dealer, _, props, source_card, _, _| {
        let amount = combat.pw_amount(p);
        let active_shiv = source_card.is_some_and(|k| combat.cards[k as usize].has_tag(CardTag::Shiv));
        if dealer == Some(owner) && props.is_powered_attack() && active_shiv { amount } else { 0 }
    }),
    untargeted_add: Some(query_untargeted_add),
    ..DEFAULT
};
