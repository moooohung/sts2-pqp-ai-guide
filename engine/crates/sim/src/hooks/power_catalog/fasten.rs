use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_modifying_block: Some(|_, _, _| {}),
    // C# FastenPower.ModifyBlockAdditive also permits powered monster-move block.
    block_additive: Some(|combat, p, owner, target, props, card, _, _| {
        let pw = &combat.powers[p as usize];
        if target == owner && props.is_powered_block()
            && card.is_none_or(|k| combat.cards[k as usize].has_tag(CardTag::Defend))
        {
            pw.amount
        } else {
            0
        }
    }),
    ..DEFAULT
};
