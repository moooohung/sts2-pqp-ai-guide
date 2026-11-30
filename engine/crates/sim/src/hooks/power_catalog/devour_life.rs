use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_card_played: Some(|combat, p, owner, k| {
        let id = combat.powers[p as usize].id;
        if combat.cards[k as usize].id == CardId::Soul && combat.cards[k as usize].owner == owner {
            combat.summon_osty(owner, combat.pw_amount(p));
        }
    }),
    ..DEFAULT
};
