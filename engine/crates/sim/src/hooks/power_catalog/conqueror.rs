use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    untargeted_mul: Untargeted::Neutral,
    damage_multiplicative: Some(|c, _, owner, _, target, props, source, _| {
        if target == Some(owner) && props.is_powered_attack()
            && source.is_some_and(|k| c.cards[k as usize].id == CardId::SovereignBlade) {
            2.0
        } else { 1.0 }
    }),
    ..DEFAULT
};
