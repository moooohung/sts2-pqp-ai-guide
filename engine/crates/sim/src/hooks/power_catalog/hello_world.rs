use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    before_hand_draw: Some(|combat, p, owner, turn_owner| {
        if owner == turn_owner && combat.cr(owner).is_player {
            let count = combat.powers[p as usize].amount.max(0) as usize;
            let generated =
                combat.generate_character_cards(owner, None, Some(CardRarity::Common), count, true);
            // HelloWorldPower.cs:28 passes Owner.Player as the creator.
            for k in generated {
                combat.add_generated_card_by(k, PileKind::Hand, PilePos::None, Some(owner));
            }
        }
    }),
    ..DEFAULT
};
