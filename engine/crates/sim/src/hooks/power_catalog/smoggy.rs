use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    allows_play,
    after_card_entered_combat: Some(|combat, _, _owner, k| {
        // SmoggyPower.cs:38-44 uses plays STARTED this turn, including
        // the currently resolving Skill that generated the new card.
        if combat.hist.play_start_cards.iter().any(|&played|
            combat.cards[played as usize].owner == _owner
            && combat.cards[played as usize].card_type == CardType::Skill) {
            combat.smog_afflict_card(_owner,k);
        }
    }),
    after_card_played: Some(|combat, _, owner, k| {
        // SmoggyPower.cs:22-36: afflict every un-afflicted owner Skill.
        if combat.cards[k as usize].owner == owner
            && combat.cards[k as usize].card_type == CardType::Skill {
            for card in combat.pile_cards(owner) { combat.smog_afflict_card(owner, card); }
        }
    }),
    after_turn_end: Some(|combat, _, owner, side| {
        // SmoggyPower.cs:46-59 clears only Smog, for participating Owner.
        if side == combat.cr(owner).side {
            combat.clear_power_affliction(owner, CardAffliction::Smog, false);
        }
    }),
    ..DEFAULT
};

pub(super) fn allows_play(c: &Combat, p: PRef, _: CId, k: KRef) -> bool {
    let card = &c.cards[k as usize];
    c.powers[p as usize].amount == 0 || card.card_type != CardType::Skill
        || card.cv.affliction != Some(CardAffliction::Smog)
}

impl Combat {
    pub(in crate::hooks) fn smog_afflict_card(&mut self, owner:CId, k:KRef) {
        let card=&mut self.cards[k as usize];
        if card.owner==owner && card.card_type==CardType::Skill
            && card.cv.affliction.is_none() && !card.bound {
            card.cv.affliction=Some(CardAffliction::Smog);
            card.cv.affliction_amount=1; // CardCmd.Afflict<Smog>(card, 1m).
        }
    }
}
