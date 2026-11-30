use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_block_cleared: Some(|combat, p, owner, creature| {
        if creature == owner {
            let amount = combat.powers[p as usize].amount;
            combat.power_gain_unpowered_block(owner, amount);
            combat.powers[p as usize].amount = 0;
            if combat.cr(owner).power_list().contains(&p) {
                combat.remove_power(owner, p);
            }
        }
    }),
    after_side_turn_start: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        if side == combat.cr(owner).side && combat.cr(owner).block == 0 {
            combat.power_gain_unpowered_block(owner, amount);
            combat.powers[p as usize].amount = 0;
        }
    }),
    ..DEFAULT
};
