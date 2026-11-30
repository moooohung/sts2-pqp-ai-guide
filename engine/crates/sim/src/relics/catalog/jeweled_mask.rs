use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        Hook::BeforeHandDraw if combat.players[owner].turn_number <= 1 => {
            // JeweledMask.BeforeHandDraw: Owner's first turn, prefer non-Innate
            // Powers, then CombatCardSelection.NextItem in draw-pile order.
            // r7 relics/shop_event.py:2127-2144 uses global round and no preference.
            let mut candidates: Vec<KRef> = combat.players[owner].draw.iter().copied()
                .filter(|&k| combat.cards[k as usize].card_type == CardType::Power)
                .collect();
            if candidates.iter().any(|&k| !combat.cards[k as usize].is_innate()) {
                candidates.retain(|&k| !combat.cards[k as usize].is_innate());
            }
            if !candidates.is_empty() {
                let i = combat.run.rngs.combat_card_selection.choice_index(candidates.len());
                let k = candidates[i];
                // JeweledMask.cs:31: SetToFreeThisCombat.
                combat.cards[k as usize].set_energy_cost(0, crate::card::CostExpiry::Combat, false);
                combat.cards[k as usize].cv.combat_star_cost_override = Some(0);
                combat.move_cards_to_pile(&[k], PileKind::Hand, PilePos::Bottom);
            }
        },
        _ => {},
    },
    ..DEFAULT
};
