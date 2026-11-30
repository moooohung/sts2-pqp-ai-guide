use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    allows_play,
    // C# SlothPower.BeforeCardPlayed: the power's own lifetime counter.
    before_card_played: Some(|combat, p, owner, k| {
        if combat.cards[k as usize].owner == owner { combat.powers[p as usize].vars[0]+=1; }
    }),
    // C# SlothPower resets only when the owner participates in turn start.
    before_side_turn_start: Some(|combat, p, owner, side| {
        if side == combat.cr(owner).side { combat.powers[p as usize].vars[0]=0; }
    }),
    ..DEFAULT
};

pub(super) fn allows_play(c: &Combat, p: PRef, _: CId, _: KRef) -> bool {
    let power = &c.powers[p as usize];
    power.vars[0] < power.amount
}
