use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // Models/Relics/PrayerWheel.cs:14 modifies run rewards only.
    // Orrery.cs:19 / Pear.cs:17 / PreciseScissors.cs:18 /
    // PaelsHorn.cs:17 / PreservedFog.cs:20 only implement AfterObtained.
    // PaelsFlesh.cs:50-91 callbacks update UI, never grant energy directly;
    // ModifyMaxEnergy (relics.rs) is its only gameplay effect.
    mask: Mask::only(&[]),
    // Models/Relics/PaelsFlesh.cs:37: Owner's third turn onward.
    // Its side-start callbacks only update UI; the energy reset uses
    // this modified maximum, including same-round extra turns.
    max_energy: |combat, _, owner, energy| if combat.players[owner].turn_number >= 3 { energy + 1 } else { energy },
    ..DEFAULT
};
