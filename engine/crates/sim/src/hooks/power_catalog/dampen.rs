use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_power_amount_changed: Some(|combat, p, owner, target, changed_id, delta, _, _| {
        if owner == target
            && changed_id == PowerId::Dampen
            && delta > 0
            && combat.powers[p as usize].payload == 0
        {
            combat.powers[p as usize].payload = 1;
            let cards = combat.pile_cards(owner);
            for k in cards {
                if combat.cards[k as usize].upgraded {
                    if combat.downgrade_card_for_dampen(k, p)
                        && combat.has_power(owner, PowerId::Hex)
                    {
                        combat.cards[k as usize].keywords |= KW_ETHEREAL;
                    }
                }
            }
        }
    }),
    on_removed: Some(|combat, p, owner| {
        // Only this Dampen's downgradedCardsToOldUpgradeLevels, even if a card changed owner.
        let dampened: Vec<KRef> = combat
            .cards
            .iter()
            .enumerate()
            .filter_map(|(i, card)| (card.cv.dampened_by == Some(p)).then_some(i as KRef))
            .collect();
        let hexed = combat.has_power(owner, PowerId::Hex);
        for k in dampened {
            // DampenPower.AfterRemoved (0.114.0) upgrades once per recorded old level.
            let repeat_upgrades = std::mem::take(&mut combat.cards[k as usize].cv.dampened_repeat_upgrades);
            for _ in 0..=repeat_upgrades {
                combat.upgrade_card(k);
            }
            combat.cards[k as usize].cv.dampened_by = None;
            if hexed {
                combat.cards[k as usize].keywords |= KW_ETHEREAL;
            }
        }
        combat.powers[p as usize].payload = 0;
        combat.dampen_clear_casters(owner);
    }),
    ..DEFAULT
};
