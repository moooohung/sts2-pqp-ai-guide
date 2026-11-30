use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // CallOfTheVoidPower.BeforeHandDraw: independent one-card samples,
    // keyword applied before entry, whole generated batch materialized first.
    before_hand_draw: Some(|combat, p, owner, turn_owner| {
        if owner == turn_owner {
            let mut generated = Vec::new();
            for _ in 0..combat.powers[p as usize].amount.max(0) {
                generated.extend(combat.generate_unlocked_owner_cards(owner, None, 1));
            }
            for &k in &generated { combat.cards[k as usize].keywords |= KW_ETHEREAL; }
            for k in generated { combat.add_generated_card_by(k, PileKind::Hand, PilePos::Bottom, Some(owner)); }
        }
    }),
    ..DEFAULT
};
