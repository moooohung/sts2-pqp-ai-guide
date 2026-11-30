use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_power_amount_changed: Some(|combat, p, owner, _, changed_id, delta, applier, _| {
        if delta > 0 && applier == Some(owner) && changed_id == PowerId::Vulnerable {
            let amount = combat.powers[p as usize].amount;
            combat.draw_cards(owner, amount, false);
        }
    }),
    ..DEFAULT
};
