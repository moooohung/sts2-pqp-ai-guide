use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // C# TyrannyPower.AfterPlayerTurnStart / r7 request_exhaust: exhaust exactly
    // min(Amount, hand) chosen hand cards.
    after_player_turn_start: Some(|combat, p, owner, _| {
        if combat.cr(owner).is_player
            && let n = (combat.pw_amount(p).max(0) as usize).min(combat.players[owner].hand.len()) as u16
            && (n > 0 || combat.collect_setup_choices)
        {
            let cards: arrayvec::ArrayVec<KRef, 10> = combat.players[owner].hand.iter().copied().collect();
            let r = crate::choice::Resolver {
                src: crate::choice::ChoiceSrc::Card(CardId::TyrannyCard),
                k: 0, target: Some(owner), step: 1, arg: 0,
            };
            let n = if combat.collect_setup_choices { combat.pw_amount(p).max(0) as u16 } else { n };
            combat.request_multi_card_choice_for_player(owner, &cards, PileKind::Hand, r, n, Some(n), false);
        }
    }),
    // C# TyrannyPower.ModifyHandDraw: +Amount.
    // DemesnePower also adds the owner's amount.
    character_modify_hand_draw: Some(|combat, p, draw| Some(draw + combat.pw_amount(p))),
    ..DEFAULT
};
