use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    mask: Mask::replace(&[Hook::AfterTurnEnd], &[]),
    after_flush: Some(|c, retained| {
        // Bookmark.cs AfterFlush: retained snapshot and local cost, including whole-hand retention.
        let options: Vec<_> = retained.iter().copied().filter(|&k| {
            let card = &c.cards[k as usize];
            !card.x_cost && card.local_energy_cost() > 0
        }).collect();
        if !options.is_empty() {
            let k = options[c.run.rngs.combat_card_selection.choice_index(options.len())];
            c.cards[k as usize].add_energy_cost(-1, crate::card::CostExpiry::Played);
        }
    }),
    ..DEFAULT
};
