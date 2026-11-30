use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_side_turn_start: Some(|combat, p, owner, side| {
        let amount = combat.powers[p as usize].amount;
        // C# SandpitPower.AfterSideTurnStartLate: every Sandpit instance loses one at
        // the start of the enemy side. PowerCmd.Decrement removes that exact instance
        // immediately at zero (including instances held in Creature::extra).
        if side == Side::Enemy {
            combat.set_recorded_power_amount(p,combat.powers[p as usize].amount-1);
            if combat.powers[p as usize].should_remove()
                && combat.cr(owner).power_list().contains(&p)
            {
                combat.remove_power(owner, p);
            }
        }
    }),
    on_removed: Some(|combat, p, owner| {
        // C# SandpitPower.AfterRemoved: if both owner and bound target are alive, the
        // target player and that player's Osty are force-killed.
        let Some(target) = combat.powers[p as usize].target else {
            combat.unported("Sandpit missing target");
            return;
        };
        if combat.cr(owner).is_dead() || combat.cr(target).is_dead() {
            return;
        }
        let osties: Vec<CId> = combat
            .allies
            .iter()
            .copied()
            .filter(|&c| {
                combat.cr(c).pet_owner == Some(target) && combat.cr(c).monster_id == "OSTY"
            })
            .collect();
        combat.force_kill_creature(target);
        for osty in osties {
            combat.force_kill_creature(osty);
        }
    }),
    ..DEFAULT
};
