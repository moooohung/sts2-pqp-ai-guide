use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_card_played: Some(|combat, p, owner, k| {
        let amount = combat.powers[p as usize].amount;
        if combat.power_private_int(owner, PowerId::Juggling, 1) == k as i32 + 1 {
            combat.set_power_private_int(owner, PowerId::Juggling, 1, 0);
            for _ in 0..amount.max(0) {
                let clone = combat.create_clone(k);
                let g = combat.cards.len() as KRef;
                combat.card_hook_mask |= CARD_HOOKS[clone.id.index()];
                combat.cards.push(clone);
                combat.add_generated_card(g, PileKind::Hand, PilePos::None, true);
            }
        }
    }),
    after_power_amount_changed: Some(|combat, _, owner, target, changed_id, delta, _, _| {
        if target == owner && changed_id == PowerId::Juggling && delta > 0 {
            let attacks = combat
                .hist
                .played_this_turn
                .iter()
                .filter(|&&(actor, played)| {
                    actor == owner
                        && combat.cards[played as usize].card_type == CardType::Attack
                })
                .count() as i32;
            combat.set_power_private_int(owner, PowerId::Juggling, 0, attacks);
        }
    }),
    after_turn_end: Some(|combat, _, owner, side| {
        if side == combat.cr(owner).side {
            combat.set_power_private_int(owner, PowerId::Juggling, 0, 0);
        }
    }),
    // JugglingPower.BeforeCardPlayed (JugglingPower.cs:36-51): the third attack's
    // clones enter the hand before its OnPlay and Enchantment.OnPlay run, so they
    // take the slot it freed and carry its pre-play enchantment status.
    before_card_played: Some(|combat, _, owner, k| {
        if combat.cards[k as usize].owner == owner
            && combat.cards[k as usize].card_type == CardType::Attack
        {
            let count = combat.power_private_int(owner, PowerId::Juggling, 0) + 1;
            combat.set_power_private_int(owner, PowerId::Juggling, 0, count);
            // JugglingPower.cs:35: remember the third Attack; AfterCardPlayed clones it.
            if count == 3 {
                combat.set_power_private_int(owner, PowerId::Juggling, 1, k as i32 + 1);
            }
        }
    }),
    ..DEFAULT
};
