use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // HangPower.ModifyDamageMultiplicative: only Hang card damage to this owner.
    damage_multiplicative: Some(|combat, p, owner, _, target, _, source_card, _| {
        let amount = combat.pw_amount(p);
        if target == Some(owner) && source_card.is_some_and(|k| combat.cards[k as usize].id == CardId::Hang) {
            amount as f64
        } else {
            1.0
        }
    }),
    untargeted_mul: Untargeted::Neutral,
    ..DEFAULT
};
