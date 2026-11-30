use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_card_played: Some(|combat, _, owner, k| {
        if combat.cards[k as usize].owner == owner {
            let tracked = combat.power_private_int(owner, PowerId::Rupture, 0);
            if tracked == k as i32 + 1 {
                let pending = combat.power_private_int(owner, PowerId::Rupture, 1);
                combat.set_power_private_int(owner, PowerId::Rupture, 0, 0);
                combat.set_power_private_int(owner, PowerId::Rupture, 1, 0);
                if pending > 0 {
                    combat.creature_apply_power(
                        owner,
                        PowerId::Strength,
                        pending,
                        Some(owner),
                        None,
                        false,
                        false,
                    );
                }
            }
        }
    }),
    after_damage_received: Some(|combat, p, owner, target, _, damage, _, _| {
        if target == owner && damage > 0 && combat.side == combat.cr(owner).side {
            let amount = combat.powers[p as usize].amount;
            let tracked = combat.power_private_int(owner, PowerId::Rupture, 0);
            if combat.active_card.is_some_and(|k| tracked == k as i32 + 1) {
                let pending = combat.power_private_int(owner, PowerId::Rupture, 1) + amount;
                combat.set_power_private_int(owner, PowerId::Rupture, 1, pending);
            } else {
                combat.creature_apply_power(
                    owner,
                    PowerId::Strength,
                    amount,
                    Some(owner),
                    None,
                    false,
                    false,
                );
            }
        }
    }),
    before_card_played: Some(|combat, _, owner, k| {
        if combat.cards[k as usize].owner == owner && combat.side == combat.cr(owner).side {
            combat.set_power_private_int(owner, PowerId::Rupture, 0, k as i32 + 1);
            combat.set_power_private_int(owner, PowerId::Rupture, 1, 0);
        }
    }),
    ..DEFAULT
};
