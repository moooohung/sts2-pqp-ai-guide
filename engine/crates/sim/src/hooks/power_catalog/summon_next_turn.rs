use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // SummonNextTurnPower.AfterPlayerTurnStart tests the snapshot but summons
    // the CURRENT amount, then removes the whole instance.
    after_player_turn_start: Some(|combat, p, owner, _| {
        if combat.powers[p as usize].vars[0] != 0 {
            combat.summon_osty(owner, combat.pw_amount(p));
            combat.remove_power(owner, p);
        }
    }),
    ..DEFAULT
};
