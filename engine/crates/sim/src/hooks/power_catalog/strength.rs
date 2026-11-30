use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    damage_additive: Some(|combat, p, owner, dealer, _, props, _, _, _| {
        let pw = &combat.powers[p as usize];
        if dealer == Some(owner) && props.is_powered_attack() {
            pw.amount
        } else {
            0
        }
    }),
    untargeted_add: Some(query_untargeted_add),
    ..DEFAULT
};
