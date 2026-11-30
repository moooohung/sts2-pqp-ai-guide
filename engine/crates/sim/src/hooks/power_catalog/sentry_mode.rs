use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // SentryModePower.BeforeHandDraw creates each BASE SweepingGaze just
    // before adding it, including when a full hand sends it to discard.
    before_hand_draw: Some(|combat, p, owner, turn_owner| {
        if owner == turn_owner {
            for _ in 0..combat.pw_amount(p) {
                if let Some(k) = combat.new_card(owner, CardId::SweepingGaze, false) {
                    combat.add_generated_card(k, PileKind::Hand, PilePos::Bottom, true);
                }
            }
        }
    }),
    ..DEFAULT
};
