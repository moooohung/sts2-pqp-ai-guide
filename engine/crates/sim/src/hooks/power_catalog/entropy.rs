use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_player_turn_start: Some(|combat, p, owner, _| {
        // C# EntropyPower.AfterPlayerTurnStart: select Amount from this player's hand.
        let hand = combat.players[owner].hand.to_vec();
        let amount = combat.powers[p as usize].amount.max(0) as u16;
        combat.request_multi_card_choice_for_player(owner, &hand, crate::combat::PileKind::Hand,
            crate::choice::Resolver { src: crate::choice::ChoiceSrc::Card(CardId::Entropy),
                k: 0, target: Some(owner), step: 0, arg: 0 },
            amount, Some(amount), false);
    }),
    ..DEFAULT
};
