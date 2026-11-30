use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_turn_end: Some(|combat, _, owner, side| {
        if side == combat.cr(owner).side {
            let apply = combat.power_private_int(owner, PowerId::Nemesis, 0) == 0;
            combat.set_power_private_int(owner, PowerId::Nemesis, 0, i32::from(apply));
            if apply {
                if let Some(intangible) = combat.creature_apply_power(
                    owner,
                    PowerId::Intangible,
                    1,
                    Some(owner),
                    None,
                    false,
                    false,
                ) {
                    combat.powers[intangible as usize].skip_next_tick = true;
                }
            } else if let Some(intangible) = combat.find_power(owner, PowerId::Intangible) {
                combat.remove_power(owner, intangible);
            }
        }
    }),
    ..DEFAULT
};
