use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // C# PanachePower.AfterCardPlayed: each instance ignores its first owner play.
    after_card_played: Some(|combat, p, owner, k| {
        if combat.cards[k as usize].owner == owner {
            if combat.powers[p as usize].vars[1] != 0 {
                combat.powers[p as usize].vars[0] += 1;
                if combat.powers[p as usize].vars[0] >= 5 {
                    let amount = combat.pw_amount(p);
                    combat.power_damage_all_enemies(owner, amount);
                    combat.powers[p as usize].vars[0] = 0;
                }
            }
            combat.powers[p as usize].vars[1] = 1;
        }
    }),
    // C# PanachePower.AfterSideTurnEnd resets CardsLeft, not alreadyApplied.
    character_after_turn_end: Some(|combat, p, owner, side| {
        let own_side = side == combat.cr(owner).side;
        if own_side {
            combat.powers[p as usize].vars[0] = 0;
        }
    }),
    ..DEFAULT
};
