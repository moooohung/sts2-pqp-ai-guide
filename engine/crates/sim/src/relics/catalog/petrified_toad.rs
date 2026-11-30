use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        Hook::BeforeCombatStartLate => {
            // PetrifiedToad.BeforeCombatStartLate -> PotionCmd.TryToProcure:
            // owner inventory, deny Sozu, notify only after successful insertion.
            combat.try_to_procure_potion(owner, PotionId::Potionshapedrock);
        },
        _ => {},
    },
    ..DEFAULT
};
