use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_energy_reset: Some(|combat, p, owner, reset_owner| {
        let amount = combat.powers[p as usize].amount;
        if reset_owner == owner && combat.cr(owner).is_player && amount != 0 {
            // PlayerCmd.GainEnergy gains nothing once CombatManager.IsEnding (e.g. a
            // Lightning Rod evoke earlier in this AfterEnergyReset killed the last enemy).
            if amount > 0 && !combat.is_over_or_ending() {
                combat.players[owner].energy += amount;
            }
            combat.powers[p as usize].amount = 0;
        }
    }),
    after_side_turn_start: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        if side == combat.cr(owner).side && combat.cr(owner).is_player && amount != 0 {
            if amount > 0 && !combat.is_over_or_ending() {
                combat.players[owner].energy += amount;
            }
            combat.powers[p as usize].amount = 0;
        }
    }),
    ..DEFAULT
};
