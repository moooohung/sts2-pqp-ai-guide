use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // ImbalancedPower.AfterDamageGiven reads DamageResult.WasFullyBlocked, decided before
    // DieForYouPower sends the unblocked rest to Osty: a hit Osty absorbs is not fully blocked.
    after_damage_given: Some(|combat, _, owner, _, dealer, _, _, _| {
        if dealer == Some(owner) && combat.damage_given_fully_blocked {
            if combat.cr(owner).monster_id == "BOWLBUG_ROCK" {
                combat.note_bowlbug_rock_fully_blocked(owner);
            } else {
                combat.stun_enemy(owner);
            }
        }
    }),
    ..DEFAULT
};
