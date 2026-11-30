use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // IceCream.ShouldPlayerResetEnergy excludes only Owner's first turn.
    should_reset_energy: |combat, owner| if combat.players[owner].turn_number != 1 { Some(false) } else { None },
    ..DEFAULT
};
