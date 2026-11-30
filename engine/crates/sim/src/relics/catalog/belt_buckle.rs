use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    potion_inventory: Some(|c, r, procured| {
        if c.run.relics[r].flag1 == procured {
            c.relic_belt_buckle_inventory(r, c.run.relics[r].owner, procured);
        }
    }),
    // Every listener inspects its OWN inventory after anyone uses a potion.
    potion_used: Some(|combat, r, _| {
        if !combat.run.relics[r].flag1 {
            combat.relic_belt_buckle_inventory(r, combat.run.relics[r].owner, false);
        }
    }),
    event: |combat, r, owner, hook, _| match hook {
        Hook::BeforeCombatStart => {
            // BeltBuckle.cs BeforeCombatStart: Owner.Potions, not seat zero.
            combat.run.relics[r].flag1 = false;
            combat.relic_belt_buckle_inventory(r, owner, false);
        },
        Hook::AfterCombatVictory => {
            combat.run.relics[r].flag1 = false;
        },
        _ => {},
    },
    ..DEFAULT
};

impl Combat {
    pub(in crate::relics) fn relic_belt_buckle_inventory(&mut self, r: usize, owner: CId, procured: bool) {
        let Some(potions) = self.relic_owner_potions(owner) else { return; };
        if potions.iter().any(Option::is_some) == procured && self.run.relics[r].flag1 == procured {
            // BeltBuckle.cs ApplyDexterity/RemoveDexterity: flag first; both
            // applier and cardSource are null, including the -2 removal.
            self.run.relics[r].flag1 = !procured;
            self.creature_apply_power(owner, PowerId::Dexterity, if procured { -2 } else { 2 }, None, None, false, false);
        }
    }

}
