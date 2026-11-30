use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_card_played: Some(|combat, _, owner, k| {
        if combat.cards[k as usize].owner == owner
            && combat.pending_play.last().is_some_and(|frame| frame.remaining == 0)
        {
            let cards_played = combat.power_private_int(owner, PowerId::Tender, 0) + 1;
            combat.set_power_private_int(owner, PowerId::Tender, 0, cards_played);
            combat.creature_apply_power(
                owner,
                PowerId::Strength,
                -1,
                None,
                None,
                false,
                false,
            );
            combat.creature_apply_power(
                owner,
                PowerId::Dexterity,
                -1,
                None,
                None,
                false,
                false,
            );
        }
    }),
    after_turn_end: Some(|combat, _, owner, side| {
        if side == Side::Player {
            let cards_played = combat.power_private_int(owner, PowerId::Tender, 0);
            combat.creature_apply_power(
                owner,
                PowerId::Strength,
                cards_played,
                None,
                None,
                false,
                false,
            );
            combat.creature_apply_power(
                owner,
                PowerId::Dexterity,
                cards_played,
                None,
                None,
                false,
                false,
            );
            combat.set_power_private_int(owner, PowerId::Tender, 0, 0);
        }
    }),
    on_removed: Some(|combat, _, owner| combat.set_power_private_int(owner, PowerId::Tender, 0, 0)),
    ..DEFAULT
};
