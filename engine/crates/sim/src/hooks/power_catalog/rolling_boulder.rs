use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // C# RollingBoulderPower.AfterPlayerTurnStart / DoDamage: each instance grows by 5.
    after_player_turn_start: Some(|combat, p, owner, _| {
        let amount = combat.powers[p as usize].amount;
        combat.power_damage_all_enemies(owner, amount);
        combat.powers[p as usize].amount += 5;
    }),
    ..DEFAULT
};
