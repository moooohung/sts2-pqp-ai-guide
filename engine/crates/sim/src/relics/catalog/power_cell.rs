use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::BeforeSideTurnStart if ev.is_player_side() && combat.players[owner].turn_number <= 1 => {
            // Models/Relics/PowerCell.cs:21: local (not global) cost, exclude X.
            // Extensions/ListExtensions.cs:10 sorts before Fisher-Yates.
            let cards: Vec<_> = combat.players[owner].draw.iter().copied().filter(|&k| {
                let card = &combat.cards[k as usize];
                !card.x_cost && card.local_energy_cost() == 0
            }).collect();
            // PowerCell.cs:23: shuffle non-Innate, then Innate, separately.
            let mut ordered = Vec::with_capacity(cards.len());
            for innate in [false, true] {
                let mut group: Vec<_> = cards.iter().copied()
                    .filter(|&k| (combat.card_keywords(k) & KW_INNATE != 0) == innate).collect();
                combat.dotnet_sort_combat_cards(&mut group);
                combat.run.rngs.combat_card_selection.shuffle(&mut group);
                ordered.extend(group);
            }
            for k in ordered.into_iter().take(2) { crate::content::move_to_hand(combat, k); }
        },
        _ => {},
    },
    ..DEFAULT
};
