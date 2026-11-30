use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    choice: Some(|combat, owner, selected| {
        if let Some(&k) = selected.first()
            && let Some(i) = combat.players[owner].hand.iter().position(|&q| q == k)
        {
            combat.players[owner].hand.remove(i);
            combat.cards[k as usize].owner = owner;
            combat.players[owner].exhaust.push(k);
            combat.fire_after_card_changed_piles(k, PileKind::Hand, None);
            combat.fire_after_card_exhausted(k);
        }
        combat.apply_relic_power(owner, PowerId::Strength, 1, Some(owner));
    }),
    event: |combat, _, owner, hook, _| match hook {
        Hook::AfterPlayerTurnStart => {
            let cards: ArrayVec<KRef, MAX_HAND_SIZE> = combat.players[owner].hand.iter().copied().collect();
            let resolver = Combat::relic_choice_resolver(RelicId::ToastyMittens, owner);
            combat.request_card_choice_for_player(owner, &cards, PileKind::Hand, resolver, false);
        },
        _ => {},
    },
    ..DEFAULT
};
