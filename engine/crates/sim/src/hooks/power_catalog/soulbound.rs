use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // SoulboundPower.AfterCardGeneratedForCombat matches the actual creator, not the card owner.
    after_card_generated: Some(|c, p, owner, card, creator| {
        if creator.is_some() && creator == c.powers[p as usize].applier
            && c.cards[card as usize].id == CardId::Soul && c.powers[p as usize].vars[0] == 0
        {
            c.powers[p as usize].vars[0] = 1;
            let amount = c.powers[p as usize].amount;
            let souls: Vec<_> = (0..amount).filter_map(|_| c.new_card(owner, CardId::Soul, false)).collect();
            for soul in souls {
                c.add_generated_card_by(soul, PileKind::Draw, PilePos::Random, Some(owner));
            }
            c.powers[p as usize].vars[0] = 0;
        }
    }),
    ..DEFAULT
};
