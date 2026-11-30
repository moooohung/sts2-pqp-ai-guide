use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // Models/Powers/VeilpiercerPower.BeforeCardPlayed consumes a stack only
    // for an owned Ethereal card in Hand/Play (not autoplay from Exhaust).
    before_card_played: Some(|combat, p, owner, k| {
        let id = combat.powers[p as usize].id;
        if combat.cards[k as usize].owner == owner && combat.cards[k as usize].is_ethereal()
            && (combat.players[owner].hand.contains(&k) || combat.players[owner].play.contains(&k))
        {
            combat.creature_apply_power(owner, id, -1, None, None, false, false);
        }
    }),
    // Models/Powers/VeilpiercerPower.TryModifyEnergyCostInCombatLate:
    // only Ethereal cards actually in the owner's hand or play pile.
    card_cost: Some(|combat, _, owner, k, _, late| {
        let card_owner = combat.cards[k as usize].owner;
        if late && card_owner == owner && combat.cards[k as usize].is_ethereal() && (combat.players[owner].hand.contains(&k) || combat.players[owner].play.contains(&k)) { Some(0) } else { None }
    }),
    ..DEFAULT
};
