use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // C# NostalgiaPower.AfterModifyingCardPlayResultLocation only flashes.
    after_modifying_card_play_result: Some(|_, _, _| {}),
    modify_card_play_result: Some(|combat, p, owner, k, _, pile, pos| {
        let card_owner = combat.cards[k as usize].owner;
        let card_type = combat.cards[k as usize].card_type;
        // C# NostalgiaPower.ModifyCardPlayResultLocation; CardModel.OnPlayWrapper
        // computes the location before recording the current play's starts/repeats.
        let started = combat.hist.play_start_cards.iter().filter(|&&q| {
            let card = &combat.cards[q as usize];
            card.owner == owner && matches!(card.card_type, CardType::Attack | CardType::Skill)
        }).count();
        if card_owner == owner && matches!(card_type, CardType::Attack | CardType::Skill)
            && pile == PileKind::Discard && (started as i32) < combat.powers[p as usize].amount
        {
            (PileKind::Draw, PilePos::Top)
        } else {
            (pile, pos)
        }
    }),
    ..DEFAULT
};
