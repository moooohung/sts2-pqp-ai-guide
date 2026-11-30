use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // C# TagTeamPower.AfterModifyingCardPlayCount removes this instance.
    after_modifying_card_play_count: Some(|combat, p, owner, _| combat.remove_power(owner, p)),
    // C# TagTeamPower.ModifyCardPlayCount: another player's enemy-targeted
    // attack consumes each applicable instance; all-enemy attacks need no target.
    modify_card_play_count: Some(|combat, p, owner, k, count| {
        if combat.cards[k as usize].card_type == CardType::Attack
            && Some(combat.cards[k as usize].owner) != combat.powers[p as usize].applier
            && match combat.card_target_type(k) {
                TargetType::AnyEnemy => combat.active_target == Some(owner),
                TargetType::AllEnemies => true,
                _ => false,
            }
        {
            count + combat.powers[p as usize].amount
        } else {
            count
        }
    }),
    ..DEFAULT
};
