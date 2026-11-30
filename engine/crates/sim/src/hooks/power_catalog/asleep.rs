use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_damage_received: Some(|combat, p, owner, target, _, damage, _, _| {
        if target == owner && damage > 0 {
            if let Some(plating) = combat.find_power(owner, PowerId::Plating) {
                combat.remove_power(owner, plating);
            }
            combat.remove_power(owner, p);
            if combat.cr(owner).monster_id == "LAGAVULIN_MATRIARCH" {
                if !combat.power_stun_enemy_with_follow_up(owner, "SLASH_MOVE", crate::monster::StunMove::Nothing) {
                    combat.unported("asleep damage wake stun");
                }
            } else {
                combat.stun_enemy(owner);
            }
        }
    }),
    after_turn_end: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        if side == combat.cr(owner).side {
            combat.set_recorded_power_amount(p,combat.powers[p as usize].amount-1);
            if combat.powers[p as usize].amount <= 0 {
                if let Some(plating) = combat.find_power(owner, PowerId::Plating) {
                    combat.remove_power(owner, plating);
                }
                // AsleepPower.cs:45-56: WakeUpMove only animates; the player-turn
                // RollMove then leaves SLEEP_MOVE through SLEEP_BRANCH.
                combat.remove_power(owner, p);
                if combat.cr(owner).monster_id != "LAGAVULIN_MATRIARCH" {
                    combat.stun_enemy(owner);
                }
            }
        }
    }),
    before_turn_end_very_early: Some(|combat, p, owner, side| {
        if side == combat.cr(owner).side && combat.powers[p as usize].amount <= 1 {
            if let Some(plating) = combat.find_power(owner, PowerId::Plating) {
                combat.remove_power(owner, plating);
            }
        }
    }),
    ..DEFAULT
};
