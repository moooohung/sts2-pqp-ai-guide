use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, ev| match hook {
        Hook::AfterAttack => {
            // Models/Relics/BoneFlute.cs AfterAttack: Owner's Osty only.
            if let Ev::Attack { attacker: Some(attacker), .. } = ev
                && combat.cr(attacker).monster_id == "OSTY"
                && combat.cr(attacker).pet_owner == Some(owner) {
                combat.relic_gain_block_for_owner(owner, 2);
            }
        },
        _ => {},
    },
    ..DEFAULT
};
