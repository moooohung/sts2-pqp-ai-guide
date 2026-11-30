use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_block_cleared: Some(|combat, p, owner, creature| {
        // powers/remaining_c.py:1622-1635. Each instance carries its own
        // SetBlock value in payload and decrements independently.
        if creature == owner {
            let block = combat.powers[p as usize].payload;
            if block > 0 {
                combat.power_gain_unpowered_block(owner, block);
            }
            combat.set_recorded_power_amount(p,combat.powers[p as usize].amount-1);
            if combat.powers[p as usize].amount <= 0
                && combat.cr(owner).power_list().contains(&p)
            {
                combat.remove_power(owner, p);
            }
        }
    }),
    ..DEFAULT
};
