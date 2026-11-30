use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    before_turn_end_early: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        // RegenPower.BeforeSideTurnEndEarly precedes orb passives.
        if side == combat.cr(owner).side && combat.cr(owner).is_alive() {
            combat.heal(owner,amount);
            combat.set_recorded_power_amount(p,combat.powers[p as usize].amount-1);
            if combat.powers[p as usize].amount<=0 {combat.remove_power(owner,p);}
        }
    }),
    ..DEFAULT
};
