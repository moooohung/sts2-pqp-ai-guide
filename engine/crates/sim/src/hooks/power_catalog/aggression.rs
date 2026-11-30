use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // powers/damage_modifiers.py AggressionPower.before_side_turn_start
    before_side_turn_start: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        if side == combat.cr(owner).side {
            let mut candidates: Vec<KRef> = combat.players[owner]
                .discard
                .iter()
                .copied()
                .filter(|&k| {
                    combat.cards[k as usize].owner == owner
                        && combat.cards[k as usize].card_type == CardType::Attack
                })
                .collect();
            combat.run.rngs.combat_card_selection.shuffle(&mut candidates);
            for k in candidates.into_iter().take(amount.max(0) as usize) {
                let pl = &mut combat.players[owner];
                if let Some(pos) = pl.discard.iter().position(|&q| q == k) {
                    pl.discard.remove(pos);
                }
                if pl.hand.len() < MAX_HAND_SIZE {
                    pl.hand.push(k);
                } else {
                    pl.discard.push(k);
                }
                if combat.card_pile(k) != PileKind::Discard {
                    combat.fire_after_card_changed_piles(k, PileKind::Discard, None);
                }
                let card = &combat.cards[k as usize];
                if card.is_upgradable()
                {
                    combat.upgrade_card(k);
                }
            }
        }
    }),
    ..DEFAULT
};
