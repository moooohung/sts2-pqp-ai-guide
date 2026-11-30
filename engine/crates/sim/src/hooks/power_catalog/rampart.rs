use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_side_turn_start: Some(|combat, p, _, side| {
        let amount = combat.powers[p as usize].amount;
        // RampartPower.cs:23 excludes every player-only extra turn.
        if side == Side::Player && combat.extra_turn_players == 0 {
            let enemies = combat.enemies.clone();
            for enemy in enemies {
                if combat.cr(enemy).is_alive()
                    && combat.cr(enemy).monster_id == "TURRET_OPERATOR"
                {
                    combat.power_gain_unpowered_block(enemy, amount);
                }
            }
        }
    }),
    ..DEFAULT
};
