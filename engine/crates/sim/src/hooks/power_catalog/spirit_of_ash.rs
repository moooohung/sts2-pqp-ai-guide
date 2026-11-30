use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    // SpiritOfAshPower.BeforeCardPlayed: Ethereal PLAY, not an exhaust hook.
    before_card_played: Some(|combat, p, owner, k| {
        if combat.cards[k as usize].owner == owner && combat.cards[k as usize].is_ethereal() {
            let gained = combat.power_gain_unpowered_block(owner, combat.pw_amount(p));
            if gained > 0 { combat.record_block_gained_event(owner, Props::UNPOWERED, None); }
        }
    }),
    ..DEFAULT
};
