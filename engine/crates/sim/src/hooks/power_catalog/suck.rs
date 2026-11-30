use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_attack: Some(|combat, p, owner, attacker, _, props, _| {
        if attacker != Some(owner) || !props.is_powered_attack() {
            return;
        }
        let qualifying = combat.power_private_int(owner, PowerId::Suck, 1);
        combat.set_power_private_int(owner, PowerId::Suck, 1, 0);
        // PowerCmd.Apply does nothing once the combat is over (every player died).
        if qualifying > 0 && !combat.is_over && !combat.is_combat_ending_live() {
            let amount = combat.powers[p as usize].amount * qualifying;
            combat.creature_apply_power(
                owner, PowerId::Strength, amount, Some(owner), None, false, false,
            );
        }
    }),
    ..DEFAULT
};

impl Combat {
    pub(in crate::hooks) fn suck_record_attack_hit(&mut self, dealer: CId, target: CId, unblocked: i32, props: Props) {
        if props.is_powered_attack() && unblocked > 0 && self.cr(target).side != self.cr(dealer).side
            && let Some(p) = self.find_power(dealer, PowerId::Suck)
        {
            let power = &mut self.powers[p as usize];
            if power.vars[2] != 2 {
                power.vars[1] += 1;
                if power.vars[2] == 1 { power.vars[2] = 2; }
            }
        }
    }
}
