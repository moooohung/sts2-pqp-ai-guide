use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterSideTurnStart if ev.is_player_side() => {
            // Crossbow.cs AfterSideTurnStart: unlocked Owner attack pool.
            // Partial epochs are not represented; preserve r7's solo pool
            // and documented Ironclad default, while MP remains fail closed.
            let generated = if combat.players.len() == 1
                && (combat.run.all_cards_unlocked != Some(true) || combat.players[owner].character.is_none()) {
                let character = combat.players[owner].character.unwrap_or(Character::Ironclad);
                if let Some(pool) = crate::cardgen::character_pool(character.into(), false, Some(CardType::Attack), None) {
                    combat.generate_pool_cards(owner, pool, 1, true).into_iter().collect::<Vec<_>>()
                } else {
                    combat.unported("Crossbow unsupported solo character pool"); Vec::new()
                }
            } else { combat.generate_unlocked_owner_cards(owner, Some(CardType::Attack), 1) };
            if let Some(&g) = generated.first() {
                combat.set_temporary_free_this_turn(g);
                combat.add_generated_card_by(g, PileKind::Hand, PilePos::Bottom, Some(owner));
            }
        },
        _ => {},
    },
    ..DEFAULT
};
