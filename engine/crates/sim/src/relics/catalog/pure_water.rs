use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        Hook::BeforeCombatStart => {
            let Some(id) = CardId::from_name("Miracle") else {
                combat.unported("PureWater Miracle");
                return;
            };
            let Some(mut card) = Card::from_factory(id, false, combat.run.new_card_id()) else {
                combat.unported("PureWater Miracle");
                return;
            };
            card.owner = PLAYER;
            let k = combat.cards.len() as KRef;
            combat.cards.push(card);
            if combat.players[PLAYER].hand.len() < MAX_HAND_SIZE {
                combat.players[PLAYER].hand.push(k);
            } else {
                combat.players[PLAYER].discard.push(k);
            }
            combat.fire_after_card_changed_piles(k, PileKind::None, None);
        },
        _ => {},
    },
    ..DEFAULT
};
