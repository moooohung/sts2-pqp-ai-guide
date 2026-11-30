use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_card_entered_combat: Some(|combat, p, _, k| {
        let owner = combat.powers[p as usize].owner;
        if combat.cards[k as usize].owner == owner {
            combat.hex_afflict_card(k);
        }
    }),
    after_power_amount_changed: Some(|combat, _, owner, target, changed_id, delta, _, _| {
        // powers/remaining_b.py:397-413.
        if target == owner
            && changed_id == PowerId::Hex
            && delta > 0
            && combat.power_private_int(owner, PowerId::Hex, 0) == 0
        {
            combat.set_power_private_int(owner, PowerId::Hex, 0, 1);
            for k in combat.pile_cards(owner) {
                if combat.cards[k as usize].owner == owner {
                    combat.hex_afflict_card(k);
                }
            }
        }
    }),
    on_removed: Some(|combat, _, owner| {
        combat.clear_power_affliction(owner, CardAffliction::Hexed, true);
        combat.set_power_private_int(owner, PowerId::Hex, 0, 0);
    }),
    ..DEFAULT
};

impl Combat {
    pub(in crate::hooks) fn hex_afflict_card(&mut self, k: KRef) {
        // powers/remaining_b.py:415-428 + cards/base.py:402-412.
        if self.cards[k as usize].cv.affliction.is_some() || self.cards[k as usize].bound {
            return;
        }
        let added_ethereal = !self.cards[k as usize].is_ethereal();
        let card = &mut self.cards[k as usize];
        card.cv.affliction = Some(CardAffliction::Hexed);
        card.cv.affliction_amount = 0;
        if added_ethereal {
            card.keywords |= KW_ETHEREAL;
            card.cv.affliction_added_ethereal = true;
        }
    }
}
