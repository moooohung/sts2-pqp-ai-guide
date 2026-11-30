use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_attack: Some(|combat, p, owner, _, _, props, card| {
        if combat.powers[p as usize].skip_next_tick || !props.has(Props::MOVE) || card.is_none() {
            return;
        }
        // SkittishPower.cs:46-47 reads this command's own Results (first result for
        // Owner), so a nested command's AfterAttack cannot consume the hit.
        let was_hit = combat.completed_attack_results.iter()
            .find(|r| r.receiver == owner).is_some_and(|r| r.unblocked != 0);
        if was_hit {
            combat.powers[p as usize].skip_next_tick = true;
            let amount = combat.powers[p as usize].amount;
            combat.power_gain_unpowered_block(owner, amount);
        }
    }),
    after_turn_end: Some(|combat, p, owner, side| {
        if side != combat.cr(owner).side {
            combat.powers[p as usize].skip_next_tick = false;
        }
    }),
    ..DEFAULT
};
