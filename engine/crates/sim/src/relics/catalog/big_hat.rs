use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterSideTurnStart if ev.is_player_side() && combat.players[owner].turn_number <= 1 => {
            // Models/Relics/BigHat.cs AfterSideTurnStart: distinct canonical
            // Ethereal cards from the unlocked Owner pool, in factory order.
            let cards = combat.generate_unlocked_ethereal_cards(owner, 2);
            for k in cards { combat.add_generated_card_by(k, PileKind::Hand, PilePos::Bottom, Some(owner)); }
        },
        _ => {},
    },
    ..DEFAULT
};
