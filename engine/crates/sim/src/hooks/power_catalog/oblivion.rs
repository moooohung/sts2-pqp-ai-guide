use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // OblivionPower.AfterCardPlayed removes the stored snapshot before Apply<Doom>.
    // A fresh mark applied during this card's OnPlay has no snapshot for that play.
    after_card_played: Some(|combat, p, owner, k| {
        if let Some(i) = combat.oblivion_cards.iter().position(|&(power, card, _)| power == p && card == k) {
            let (_, _, amount) = combat.oblivion_cards.remove(i);
            combat.apply_power_from(owner, PowerId::Doom, amount, combat.powers[p as usize].applier, None);
        }
    }),
    // OblivionPower.BeforeCardPlayed: snapshot amount only for Applier.Player.
    before_card_played: Some(|combat, p, owner, k| {
        if combat.powers[p as usize].applier.is_some_and(|a|
            combat.players.is_player(a) && combat.cards[k as usize].owner == a)
        {
            if combat.oblivion_cards.iter().any(|&(power, card, _)| power == p && card == k) {
                combat.unported("Oblivion duplicate in-flight card");
            } else {
                combat.oblivion_cards.push((p, k, combat.pw_amount(p)));
            }
        }
    }),
    // OblivionPower.AfterSideTurnEnd expires every applier's mark on PLAYER end.
    character_after_turn_end: Some(|combat, p, owner, side| {
        if side == Side::Player {
            combat.oblivion_cards.retain(|&(power, _, _)| power != p);
            combat.remove_power(owner, p);
        }
    }),
    ..DEFAULT
};
