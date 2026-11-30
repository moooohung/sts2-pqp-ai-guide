use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    damage_multiplicative: Some(|combat, _, owner, dealer, target, props, _, fault| {
        if target == Some(owner) && props.is_powered_attack() {
            let mut m = VULNERABLE_MULTIPLIER;
            // VulnerablePower.ModifyDamageMultiplicative calls PaperPhrog,
            // then dealer (or PetOwner) Cruelty, then Debilitate. PaperPhrog
            // belongs to the dealer's Player, not an attacking pet's owner.
            // VulnerablePower.ModifyDamageMultiplicative looks up
            // dealer.Player.GetRelic<PaperPhrog>(), not any party relic.
            if let Some(dealer) = dealer
                && combat.players.is_player(dealer) && target != Some(dealer)
            {
                m += combat.owned_relic_damage_points(dealer, RelicId::PaperPhrog, fault) / 100.0;
            }
            if let Some(cr) = dealer.and_then(|d| combat.find_power(d, PowerId::Cruelty)
                .or_else(|| combat.cr(d).pet_owner.and_then(|o| combat.find_power(o, PowerId::Cruelty))))
            {
                m += combat.powers[cr as usize].amount as f64 / 100.0;
            }
            if combat.has_power(owner, PowerId::Debilitate) {
                m += m - 1.0;
            }
            m
        } else {
            1.0
        }
    }),
    tick_enemy_side: Some(families::vulnerable_tick_enemy_side),
    untargeted_mul: Untargeted::Neutral,
    ..DEFAULT
};
