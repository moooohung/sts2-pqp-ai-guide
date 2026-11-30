use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, _, owner, hook, _| match hook {
        Hook::BeforeCombatStart => {
            // Models/Relics/SneckoEye.cs:33: Owner.Creature (ApplyPower).
            combat.apply_relic_power(owner, PowerId::Confused, 1, Some(owner));
        },
        _ => {},
    },
    // Models/Relics/SneckoEye.cs:38: owner guard above.
    hand_draw: |_, _, _, draw, late| if !late { draw + 2 } else { draw },
    ..DEFAULT
};
