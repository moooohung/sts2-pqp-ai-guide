use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, _| match hook {
        Hook::BeforeCombatStart => {
            combat.run.relics[r].flag1 = false;
            combat.relic_red_skull_check(r, owner);
        },
        Hook::AfterCurrentHpChanged => {
            // RedSkull.cs checks its Owner after ANY HP change in progress;
            // the event's creature is intentionally not used as a filter.
            if !combat.is_over {
                combat.relic_red_skull_check(r, owner);
            }
        },
        Hook::AfterCombatEnd => combat.run.relics[r].flag1 = false,
        _ => {},
    },
    ..DEFAULT
};

impl Combat {
    pub(in crate::relics) fn relic_red_skull_check(&mut self, r: usize, owner: CId) {
        let low = self.cr(owner).hp <= self.cr(owner).max_hp * 50 / 100;
        if low && !self.run.relics[r].flag1 {
            self.apply_relic_power(owner, PowerId::Strength, 3, Some(owner));
            self.run.relics[r].flag1 = true;
        } else if !low && self.run.relics[r].flag1 {
            self.apply_relic_power(owner, PowerId::Strength, -3, Some(owner));
            self.run.relics[r].flag1 = false;
        }
    }
}
