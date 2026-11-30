use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterCardPlayed => {
            // MummifiedHand.cs AfterCardPlayed: only Owner's powers in progress.
            if let Ev::Card(k) = ev
                && !combat.is_over && combat.cards[k as usize].owner == owner
                && combat.cards[k as usize].card_type == CardType::Power
            {
                combat.relic_mummified_hand(owner);
            }
        },
        _ => {},
    },
    ..DEFAULT
};

impl Combat {
    pub(in crate::relics) fn relic_mummified_hand(&mut self, owner: CId) {
        // MummifiedHand.cs:31-46 has four ordered fallback pools. None ignores
        // local/global cost modifiers; CostsEnergyOrStars(true) includes both.
        let hand = self.players[owner].hand.clone();
        let preferred: ArrayVec<KRef, MAX_HAND_SIZE> = hand.iter().copied().filter(|&k| {
            let card = &self.cards[k as usize];
            (!card.x_cost && card.original_cost > 0) || card.star_cost > 0
        }).collect();
        let mut paying = ArrayVec::<KRef, MAX_HAND_SIZE>::new();
        for &k in &hand {
            if (!self.cards[k as usize].x_cost && self.modified_card_cost(owner, k) > 0)
                || (!self.cards[k as usize].star_x && self.modified_star_cost(k) > 0) {
                paying.push(k);
            }
        }
        let first: ArrayVec<KRef, MAX_HAND_SIZE> = preferred.iter().copied()
            .filter(|k| paying.contains(k)).collect();
        let candidates = if !first.is_empty() { &first }
            else if !paying.is_empty() { &paying }
            else if !preferred.is_empty() { &preferred }
            else { &hand };
        if candidates.is_empty() { return; }
        let i = self.run.rngs.combat_card_selection.choice_index(candidates.len());
        let card = &mut self.cards[candidates[i] as usize];
        card.set_energy_cost(0, crate::card::CostExpiry::TurnOrPlayed, false);
        card.cv.turn_star_cost_override = Some(0);
    }
}
