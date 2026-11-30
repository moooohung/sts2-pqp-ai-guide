use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_damage_received: Some(|combat, p, owner, target, _, damage, _, _| {
        if target == owner
            && damage > 0
            && combat.cr(owner).hp <= combat.powers[p as usize].amount
        {
            // PlowPower.AfterDamageReceived: every TemporaryStrengthPower instance
            // (e.g. Crush Under), then Strength, then the stun, then Plow itself.
            for t in combat.cr(owner).power_list() {
                if Combat::is_temporary_strength(combat.powers[t as usize].id) {
                    combat.remove_power(owner, t);
                }
            }
            if let Some(strength) = combat.find_power(owner, PowerId::Strength) {
                combat.remove_power(owner, strength);
            }
            if !combat.power_stun_enemy_with_follow_up(owner, "BEAST_CRY_MOVE", crate::monster::StunMove::Nothing) {
                combat.stun_enemy(owner);
            }
            combat.remove_power(owner, p);
        }
    }),
    ..DEFAULT
};
