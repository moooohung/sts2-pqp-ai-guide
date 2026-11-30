use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_card_played: Some(|combat, p, owner, k| {
        let amount = combat.powers[p as usize].amount;
        if combat.cards[k as usize].card_type == CardType::Skill {
            combat.creature_apply_power(
                owner,
                PowerId::Strength,
                amount,
                None,
                None,
                false,
                false,
            );
        }
    }),
    ..DEFAULT
};
