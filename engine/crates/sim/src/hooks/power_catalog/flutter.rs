use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_damage_received: Some(|combat, p, owner, target, _, damage, _, props| {
        if target == owner && damage > 0 && props.is_powered_attack() {
            combat.powers[p as usize].amount -= 1;
            if combat.powers[p as usize].amount <= 0 {
                combat.remove_power(owner, p);
                // C# FlutterPower.AfterDamageReceived supplies
                // StateLog.Last().GetNextState(), not Last().Id.
                let next = combat.cr(owner).ai.as_ref().and_then(|ai|
                    ai.log.last().map(|&last| ai.follow_up(last)));
                if let Some(next) = next {
                    combat.stun_enemy_with_move(owner, crate::monster::StunMove::Nothing, Some(next));
                } else {
                    combat.unported("Flutter requires logged move follow-up");
                }
            }
        }
    }),
    damage_multiplicative: Some(|_, _, owner, _, target, props, _, _| {
        if target == Some(owner) && props.is_powered_attack() { 0.5 } else { 1.0 }
    }),
    untargeted_mul: Untargeted::Neutral,
    ..DEFAULT
};
