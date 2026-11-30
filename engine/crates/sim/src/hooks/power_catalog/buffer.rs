use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    hp_lost: Some(|combat, p, c, target, hook, amount, card_source| {
        if hook != Hook::ModifyHpLostLate {
            combat.unported("modify_hp_lost");
            return amount;
        }
        // BufferPower.ModifyHpLostAfterOstyLate only zeroes the loss; its PowerCmd.Decrement
        // runs in ApplyDamageResults (`after_modifying_hp_lost_after_osty`).
        if target == c
            && combat.powers[p as usize].amount > 0
            && !card_source.is_some_and(|k| combat.cards[k as usize].id == CardId::BrightestFlame)
        {
            0
        } else {
            amount
        }
    }),
    ..DEFAULT
};
