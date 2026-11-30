use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_damage_received: Some(|combat, p, owner, target, _, damage, _, _| {
        if target == owner
            && damage > 0
            && combat.cr(owner).hp <= combat.powers[p as usize].amount
        {
            combat.remove_power(owner, p);
            if combat.cr(owner).monster_id == "TERROR_EEL" {
                if !combat.power_stun_enemy_with_follow_up(owner, "TERROR_MOVE", crate::monster::StunMove::Nothing) {
                    combat.unported("shriek stun state");
                }
            } else {
                combat.stun_enemy(owner);
            }
        }
    }),
    ..DEFAULT
};
