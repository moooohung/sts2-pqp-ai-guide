use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_damage_received: Some(|combat, p, owner, target, _, damage, _, _| {
        if target == owner && damage > 0 {
            combat.powers[p as usize].amount -= 1;
            if combat.powers[p as usize].amount <= 0 {
                combat.remove_power(owner, p);
                if combat.cr(owner).monster_id == "SLUMBERING_BEETLE" {
                    if !combat.power_stun_enemy_with_follow_up(
                        owner, "ROLL_OUT_MOVE", crate::monster::StunMove::BeetleWakeUp,
                    ) {
                        combat.unported("slumber damage wake stun");
                    }
                }
            }
        }
    }),
    after_turn_end: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        if side == combat.cr(owner).side {
            combat.set_recorded_power_amount(p,combat.powers[p as usize].amount-1);
            if combat.powers[p as usize].amount <= 0 {
                combat.remove_power(owner, p);
                if combat.cr(owner).monster_id == "SLUMBERING_BEETLE" {
                    // SlumberPower.cs:40-51: WakeUpMove removes Plating; the
                    // player-turn RollMove leaves SNORE_MOVE through SNORE_NEXT.
                    if let Some(plating) = combat.find_power(owner, PowerId::Plating) {
                        combat.remove_power(owner, plating);
                    }
                }
            }
        }
    }),
    ..DEFAULT
};
