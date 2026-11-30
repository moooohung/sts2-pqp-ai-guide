use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    block_additive: Some(|combat, p, owner, target, props, card, _, _| {
        let pw = &combat.powers[p as usize];
        if let Some(k) = card {
            if combat.cards[k as usize].owner != owner {
                return 0;
            }
        } else if target != owner {
            return 0;
        }
        if !props.is_powered_block() {
            0
        } else {
            pw.amount
        }
    }),
    ..DEFAULT
};
