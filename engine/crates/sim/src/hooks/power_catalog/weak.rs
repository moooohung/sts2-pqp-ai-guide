use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    damage_multiplicative: Some(|combat, _, owner, dealer, target, props, _, fault| {
        if dealer == Some(owner) && props.is_powered_attack() {
            // Keep these C# decimal percentages integral until the final
            // division: 60% with Debilitate is 20%, not 19.999...%.
            let mut percent = WEAK_MULTIPLIER * 100.0;
            // WeakPower.cs:36 -> PaperKrane.cs:16: target.Player's relic,
            // not the weakened dealer's relic or a pet owner's inventory.
            if let Some(target) = target
                && combat.players.is_player(target) {
                percent += combat.owned_relic_damage_points(target, RelicId::PaperKrane, fault);
            }
            if combat.has_power(owner, PowerId::Debilitate) {
                // Models/Powers/DebilitatePower.cs:39.
                percent -= 100.0 - percent;
            }
            percent / 100.0
        } else {
            1.0
        }
    }),
    tick_enemy_side: Some(families::vulnerable_tick_enemy_side),
    untargeted_mul: Untargeted::Query,
    ..DEFAULT
};
