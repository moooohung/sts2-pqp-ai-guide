use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterSideTurnStart if ev.is_player_side() => {
            // SealOfGold.cs:25-32 checks and spends Owner.Gold, never another
            // player's inventory. Missing teammate entry gold fails closed.
            if let Some(gold) = combat.relic_owner_gold(owner) {
                if gold >= 3 {
                    combat.relic_gain_energy_for_owner(owner, 1);
                    if owner == PLAYER { combat.run.gold -= 3; }
                    else { combat.players[owner].gold = Some(gold - 3); }
                }
            }
        },
        _ => {},
    },
    ..DEFAULT
};
