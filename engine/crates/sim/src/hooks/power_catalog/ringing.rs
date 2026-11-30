use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    allows_play,
    after_card_entered_combat: Some(|combat, p, _, k| {
        let owner = combat.powers[p as usize].owner;
        combat.ringing_afflict_card(owner, k);
    }),
    after_power_amount_changed: Some(|combat, _, owner, target, changed_id, delta, _, _| {
        // powers/remaining_c.py:284-295.
        if target == owner && changed_id == PowerId::Ringing && delta > 0 {
            for k in combat.pile_cards(owner) {
                combat.ringing_afflict_card(owner, k);
            }
        }
    }),
    after_turn_end: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        // powers/remaining_c.py:304-310.
        if side == combat.cr(owner).side {
            combat.powers[p as usize].amount = 0;
            combat.clear_power_affliction(owner, CardAffliction::Ringing, false);
        }
    }),
    on_removed: Some(|combat, _, owner| {
        combat.clear_power_affliction(owner, CardAffliction::Ringing, false);
    }),
    ..DEFAULT
};

pub(super) fn allows_play(c: &Combat, _: PRef, _: CId, k: KRef) -> bool {
    c.cards[k as usize].cv.affliction != Some(CardAffliction::Ringing) || c.hist.play_starts_this_turn <= 0
}

impl Combat {
    pub(in crate::hooks) fn ringing_afflict_card(&mut self, owner: CId, k: KRef) {
        // RingingPower.cs AfterApplied / AfterCardEnteredCombat: Afflict<Ringing>(1m).
        let card = &mut self.cards[k as usize];
        if card.owner != owner || card.cv.affliction.is_some() || card.bound {
            return;
        }
        card.cv.affliction = Some(CardAffliction::Ringing);
        card.cv.affliction_amount = 1;
    }
}
