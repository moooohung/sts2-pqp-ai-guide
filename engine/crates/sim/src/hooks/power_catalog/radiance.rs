use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_energy_reset: Some(|combat, p, owner, reset_owner| {
        let amount = combat.powers[p as usize].amount;
        if reset_owner == owner && combat.cr(owner).is_player {
            if !combat.is_over_or_ending() {combat.players[owner].energy += 1;}
            combat.set_recorded_power_amount(p,combat.powers[p as usize].amount-1);
            // The listener snapshot survives combat-end power removal.
            combat.powers[p as usize].vars[0]=combat.round as i32;
        }
    }),
    after_side_turn_start: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        if side == combat.cr(owner).side
            && combat.cr(owner).is_player
            && combat.power_private_int(owner, PowerId::Radiance, 0) != combat.round as i32
        {
            if !combat.is_over_or_ending() {combat.players[owner].energy += 1;}
            combat.set_recorded_power_amount(p,combat.powers[p as usize].amount-1);
            combat.powers[p as usize].vars[0]=combat.round as i32;
            if combat.powers[p as usize].amount <= 0
                && combat.cr(owner).power_list().contains(&p)
            {
                combat.remove_power(owner, p);
            }
        }
    }),
    ..DEFAULT
};
