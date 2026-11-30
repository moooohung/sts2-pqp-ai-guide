use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_power_amount_changed: Some(|combat, p, owner, target, changed_id, delta, _, _| {
        // powers/remaining_a.py:218-232. Every positive application becomes an
        // independent 10-card countdown; r7 leaves the visible amount at that delta.
        if target == owner && changed_id == PowerId::Automation && delta > 0 {
            // C# AutomationPower.Data starts at 10; frozen r7's
            // representative cards_left survives _add_instance.
            if combat.powers[p as usize].vars[0] == 0 {
                combat.powers[p as usize].vars[0] = 10;
            }
            combat.automation_add_instance(owner, delta);
            combat.powers[p as usize].amount = delta;
        }
    }),
    on_card_drawn: Some(|combat, _, owner, k| {
        // powers/remaining_a.py:233-254.
        if combat.cards[k as usize].owner != owner {
            return;
        }
        let energy = combat.automation_on_draw(owner);
        if energy <= 0 {
            return;
        }
        if !combat.players.is_player(owner) {
            combat.unported("automation non-player energy");
        } else if combat.cr(owner).is_alive() && !combat.is_over_or_ending() {
            combat.players[owner].energy += energy;
        }
    }),
    on_removed: Some(|combat, _, owner| combat.automation_clear_instances(owner)),
    ..DEFAULT
};
