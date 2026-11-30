use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, _, hook, _| match hook {
        // RuinedHelmet.cs resets only AfterCombatEnd. Resetting here at
        // BeforeCombatStart could erase an earlier Vajra/Girya activation.
        Hook::AfterCombatEnd => {
            combat.run.relics[r].flag1 = false;
        },
        _ => {},
    },
    power_received: |c, r, owner, id, amount, target| {
        if target == owner && id == PowerId::Strength && amount > 0 && !c.run.relics[r].flag1 {
            // RuinedHelmet.cs TryModifyPowerAmountReceived / AfterModifying...:
            // first positive Strength received by Owner only; reset AfterCombatEnd.
            c.run.relics[r].flag1 = true;
            amount * 2
        } else {
            amount
        }
    },
    ..DEFAULT
};
