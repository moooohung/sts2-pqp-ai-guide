use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_card_entered_combat: Some(|combat, p, _, k| {
        let owner = combat.powers[p as usize].owner;
        combat.tangled_afflict_card(owner, k);
    }),
    after_power_amount_changed: Some(|combat, _, owner, target, changed_id, delta, _, _| {
        // powers/remaining_c.py:1384-1400.
        if target == owner
            && changed_id == PowerId::Tangled
            && delta > 0
            && combat.power_private_int(owner, PowerId::Tangled, 0) == 0
        {
            combat.set_power_private_int(owner, PowerId::Tangled, 0, 1);
            for k in combat.pile_cards(owner) {
                combat.tangled_afflict_card(owner, k);
            }
        }
    }),
    after_turn_end: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        // powers/remaining_c.py:1421-1432.
        if side == combat.cr(owner).side {
            combat.powers[p as usize].amount = 0;
            combat.clear_power_affliction(owner, CardAffliction::Entangled, false);
        }
    }),
    card_cost: Some(|combat, p, owner, k, cost, late| {
        let card_owner = combat.cards[k as usize].owner;
        let card_type = combat.cards[k as usize].card_type;
        let amount = combat.powers[p as usize].amount;
        if !late && card_owner == owner && card_type == CardType::Attack && combat.cards[k as usize].cv.affliction == Some(CardAffliction::Entangled) { Some(cost + amount) } else { None }
    }),
    on_removed: Some(|combat, _, owner| {
        combat.clear_power_affliction(owner, CardAffliction::Entangled, false);
        combat.set_power_private_int(owner, PowerId::Tangled, 0, 0);
    }),
    ..DEFAULT
};

impl Combat {
    pub(in crate::hooks) fn tangled_afflict_card(&mut self, owner: CId, k: KRef) {
        // powers/remaining_c.py:1359-1377.
        let card = &mut self.cards[k as usize];
        if card.owner != owner
            || card.card_type != CardType::Attack
            || card.cv.affliction.is_some()
            || card.bound
        {
            return;
        }
        card.cv.affliction = Some(CardAffliction::Entangled);
        card.cv.affliction_amount = 1; // TangledPower.cs:30,38 Afflict<Entangled>(1m).
    }
}
