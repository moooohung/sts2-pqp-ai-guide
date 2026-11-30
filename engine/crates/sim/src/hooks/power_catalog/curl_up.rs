use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_card_played: Some(|combat, p, owner, k| {
        let amount = combat.powers[p as usize].amount;
        let tracked = combat.power_private_int(owner, PowerId::CurlUp, 0);
        if tracked == k as i32 + 1 {
            combat.set_power_private_int(owner, PowerId::CurlUp, 0, 0);
            combat.power_gain_unpowered_block(owner, amount);
            combat.remove_power(owner, p);
        }
    }),
    after_damage_received: Some(|combat, _, owner, target, dealer, _, _, props| {
        if target == owner
            && props.is_powered_attack()
            && dealer.is_some()
            && combat.power_private_int(owner, PowerId::CurlUp, 0) == 0
            && let Some(k) = combat.active_card
        {
            combat.set_power_private_int(owner, PowerId::CurlUp, 0, k as i32 + 1);
        }
    }),
    ..DEFAULT
};
