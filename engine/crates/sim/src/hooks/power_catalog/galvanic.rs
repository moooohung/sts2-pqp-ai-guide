use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_card_entered_combat: Some(|combat, _, _, k| combat.galvanic_afflict_card(k)),
    after_card_played: Some(|combat, p, owner, k| {
        let amount = combat.powers[p as usize].amount;
        if combat.cards[k as usize].cv.affliction == Some(CardAffliction::Galvanized) {
            let target = combat.cards[k as usize].owner;
            combat.deal_sourceless_damage(target, amount, Props::UNPOWERED.or(Props::MOVE));
        }
    }),
    before_combat_start: Some(|combat, _| {
        for k in combat.all_players_pile_cards() {
            combat.galvanic_afflict_card(k);
        }
    }),
    ..DEFAULT
};

impl Combat {
    pub(in crate::hooks) fn galvanic_afflict_card(&mut self, k: KRef) {
        if self.cards[k as usize].card_type != CardType::Power {
            return;
        }
        match self.cards[k as usize].cv.affliction {
            None => {
                self.cards[k as usize].cv.affliction = Some(CardAffliction::Galvanized);
                self.cards[k as usize].cv.affliction_amount = 0;
            }
            Some(CardAffliction::Galvanized) => {}
            Some(_) => {}
        }
    }
}
