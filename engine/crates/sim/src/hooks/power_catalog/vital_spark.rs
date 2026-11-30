use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // powers/remaining_c.py VitalSparkPower.after_card_entered_combat.
    after_card_entered_combat: Some(|combat, p, _, k| {
        if combat.cards[k as usize].cv.affliction.is_none()
            && combat.cards[k as usize].card_type == CardType::Skill
        {
            combat.cards[k as usize].cv.affliction = Some(CardAffliction::Tainted);
            combat.cards[k as usize].cv.affliction_amount = combat.powers[p as usize].amount;
        }
    }),
    // powers/remaining_c.py VitalSparkPower.after_card_played.
    after_card_played: Some(|combat, p, owner, k| {
        let amount = combat.powers[p as usize].amount;
        if combat.cards[k as usize].cv.affliction == Some(CardAffliction::Tainted) {
            let target = combat.cards[k as usize].owner;
            combat.apply_power_to(target, PowerId::Tainted, amount, None);
        }
    }),
    after_power_amount_changed: Some(|combat, p, owner, target, changed_id, _, _, _| {
        // powers/remaining_c.py VitalSparkPower.after_power_amount_changed.
        if target == owner && changed_id == PowerId::VitalSpark {
            let amount = combat.powers[p as usize].amount;
            for k in combat.all_players_pile_cards() {
                if combat.cards[k as usize].cv.affliction == Some(CardAffliction::Tainted) {
                    combat.cards[k as usize].cv.affliction_amount = amount;
                }
            }
        }
    }),
    before_combat_start: Some(|combat, p| {
        // powers/remaining_c.py VitalSparkPower.before_combat_start.
        let amount = combat.powers[p as usize].amount;
        for k in combat.all_players_pile_cards() {
            combat.vital_spark_afflict_skill(k, amount, true);
        }
    }),
    on_removed: Some(|combat, _, _| {
        // powers/remaining_c.py VitalSparkPower.on_removed.
        for k in combat.all_players_pile_cards() {
            if combat.cards[k as usize].cv.affliction == Some(CardAffliction::Tainted) {
                combat.cards[k as usize].cv.affliction = None;
                combat.cards[k as usize].cv.affliction_amount = 0;
            }
        }
    }),
    ..DEFAULT
};

impl Combat {
    pub(in crate::hooks) fn vital_spark_afflict_skill(&mut self, k: KRef, amount: i32, stack: bool) {
        if self.cards[k as usize].card_type != CardType::Skill {
            return;
        }
        let cv = &mut self.cards[k as usize].cv;
        match cv.affliction {
            Some(CardAffliction::Tainted) if stack => cv.affliction_amount += amount,
            Some(_) => {}
            None => {
                cv.affliction = Some(CardAffliction::Tainted);
                cv.affliction_amount = amount;
            }
        }
    }
}
