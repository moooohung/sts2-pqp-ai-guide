use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // C# CalamityPower.AfterCardPlayed / CardFactory.GetForCombat uses current
    // Amount, replacement sampling and the owner's character/player-count pool.
    after_card_played: Some(|combat, p, owner, k| {
        let id = combat.powers[p as usize].id;
        if combat.power_card_amount_take(owner, id, k) > 0 {
            let Some(character) = combat.players[owner].character else {
                combat.unported("Calamity owner character not supplied");
                return;
            };
            // The MP lists are read in GenerateAllCards order from C#
            // Models/CardPools/{Character}CardPool.cs, then filtered exactly like
            // CardFactory.FilterForCombat / FilterForPlayerCount. r7 pools are solo-only.
            let Some(pool) = crate::cardgen::character_pool(character.into(), combat.players.len() > 1, Some(CardType::Attack), None) else {
                combat.unported("Calamity character pool");
                return;
            };
            if pool.is_empty() {
                combat.unported("Calamity empty attack pool");
                return;
            }
            let mut remaining = combat.pw_amount(p).max(0) as usize;
            let mut generated = Vec::new();
            while remaining > 0 {
                let count = remaining.min(10);
                generated.extend(combat.generate_pool_cards(owner, pool, count, false));
                remaining -= count;
            }
            // C# materializes the whole generated list before entering any card.
            for card in generated {
                combat.add_generated_card(card, PileKind::Hand, PilePos::Bottom, true);
            }
        }
    }),
    // C# CalamityPower.BeforeCardPlayed records this owner's attacks.
    before_card_played: Some(|combat, p, owner, k| {
        let id = combat.powers[p as usize].id;
        if combat.cards[k as usize].owner == owner && combat.cards[k as usize].card_type == CardType::Attack {
            combat.power_card_amount_set(owner, id, k, combat.pw_amount(p));
        }
    }),
    ..DEFAULT
};
