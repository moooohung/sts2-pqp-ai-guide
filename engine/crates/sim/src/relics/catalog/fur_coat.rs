use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // Original FurCoat also affects newly added enemies. Bookmark is dispatched
    // with the retained-card snapshot at AfterFlush, never r7's AfterTurnEnd.
    mask: Mask::add(&[Hook::AfterCreatureAddedToCombat]),
    event: |combat, r, _, hook, ev| match hook {
        Hook::BeforeCombatStart => {
            // Models/Relics/FurCoat.cs BeforeCombatStart: marked coordinates,
            // not the owner seat or act index; SetCurrentHp is not damage.
            if combat.run.coord.is_some_and(|coord| combat.run.relics[r].fur_coat_has_coord(coord)) {
                for e in combat.hittable_enemies() {
                    combat.relic_fur_coat_set_hp(e);
                }
            }
        },
        Hook::AfterCreatureAddedToCombat => {
            // FurCoat.cs AfterCreatureAddedToCombat also affects later enemies.
            if let Ev::Creature(c) = ev
                && combat.cr(c).side == Side::Enemy
                && combat.run.coord.is_some_and(|coord| combat.run.relics[r].fur_coat_has_coord(coord)) {
                combat.relic_fur_coat_set_hp(c);
            }
        },
        _ => {},
    },
    ..DEFAULT
};

impl Combat {
    pub(in crate::relics) fn relic_fur_coat_set_hp(&mut self, creature: CId) {
        // CreatureCmd.SetCurrentHp: notify HP listeners, not damage listeners.
        let before = self.cr(creature).hp;
        self.cr_mut(creature).hp = 1;
        if before != 1 { self.after_hp_changed(creature, 1 - before); }
    }
}
