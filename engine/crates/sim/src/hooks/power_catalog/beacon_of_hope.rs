use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_block_gained: Some(|combat, p, owner, creature, amount| {
        // C# BeaconOfHopePower.AfterBlockGained: share half the block during
        // the owner's side, with a per-instance recursion guard.
        if creature != owner || amount < 2 || combat.side != combat.cr(owner).side
            || combat.powers[p as usize].vars[0] != 0
        {
            return;
        }
        combat.powers[p as usize].vars[0] = 1;
        for player in 0..combat.players.len() as CId {
            if player != owner && combat.cr(player).is_alive() {
                combat.power_gain_unpowered_block(player, amount / 2);
            }
        }
        combat.powers[p as usize].vars[0] = 0;
    }),
    ..DEFAULT
};
