use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // SicEmPower.AfterDamageGiven: even fully blocked hits count, but only this
    // mark's applier's Osty summons, never a teammate's Osty or the player.
    after_damage_given: Some(|combat, p, owner, target, dealer, _, _, _| {
        if target == owner && let Some(d) = dealer
            && combat.cr(d).monster_id == "OSTY"
            && let Some(summoner) = combat.cr(d).pet_owner
            && combat.powers[p as usize].applier == Some(summoner)
        {
            combat.summon_osty(summoner, combat.pw_amount(p));
        }
    }),
    character_after_turn_end: Some(families::sic_em_character_after_turn_end),
    ..DEFAULT
};
