use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_card_played: Some(|combat, p, owner, k| {
        // C# StranglePower.AfterCardPlayed removes the snapshot before damage.
        if let Some(i) = combat.strangle_cards.iter().position(|&(power, card, _)| power == p && card == k) {
            let (_, _, recorded) = combat.strangle_cards.remove(i);
            combat.deal_damage(None, owner, recorded, Props::UNBLOCKABLE.or(Props::UNPOWERED));
        }
    }),
    after_turn_end: Some(|combat, p, owner, side| {
        // C# StranglePower.AfterSideTurnEnd: only the owner's participants expire.
        if side == combat.cr(owner).side {
            combat.remove_power(owner, p);
        }
    }),
    before_card_played: Some(|combat, p, owner, k| {
        // C# StranglePower.BeforeCardPlayed: snapshot per card and per applier.
        if combat.powers[p as usize].applier.is_some_and(|a|
            combat.players.is_player(a) && combat.cards[k as usize].owner == a)
        {
            if combat.strangle_cards.iter().any(|&(power, card, _)| power == p && card == k) {
                combat.unported("Strangle duplicate in-flight card");
            } else {
                combat.strangle_cards.push((p, k, combat.powers[p as usize].amount));
            }
        }
    }),
    on_removed: Some(|combat, p, _| {
        combat.strangle_cards.retain(|&(power, _, _)| power != p);
    }),
    ..DEFAULT
};
