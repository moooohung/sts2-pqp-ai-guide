use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // Normal discard history, hooks, replacement draw and Sly.
    choice: Some(|combat, owner, selected| combat.discard_cards(owner, selected, selected.len() as i32)),
    event: |combat, _, owner, hook, _| match hook {
        Hook::AfterPlayerTurnStart if combat.round == 1 && combat.pending_choice.is_none() && !combat.players[owner].hand.is_empty() => {
            let cards: ArrayVec<KRef, MAX_HAND_SIZE> = combat.players[owner].hand.iter().copied().collect();
            let resolver = Combat::relic_choice_resolver(RelicId::GamblingChip, owner);
            combat.request_multi_card_choice_for_player(owner,
                &cards,
                PileKind::Hand,
                resolver,
                0,
                Some(cards.len() as u16),
                true,
            );
        },
        _ => {},
    },
    ..DEFAULT
};
