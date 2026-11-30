use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    // BoneTea.AfterPlayerTurnStart upgrades the drawn hand, not the empty
    // pre-draw hand at r7 AfterSideTurnStart.
    // C# GamblingChip.AfterPlayerTurnStart shares this hook, so inventory
    // listener order determines whether the selected/refilled hand is upgraded.
    // r7 relics/shop_event.py:1146-1169 uses AfterSideTurnStart instead;
    // relics/rare.py:309-328 keeps GamblingChip in AfterPlayerTurnStart.
    mask: Mask::only(&[Hook::AfterPlayerTurnStart]),
    event: |combat, r, owner, hook, _| match hook {
        Hook::AfterPlayerTurnStart if combat.players[owner].turn_number <= 1 && combat.run.relics[r].counter < 1 => {
            // BoneTea.AfterPlayerTurnStart. Counter stores 1 - CombatsLeft
            // for compatibility with existing saved r7 used-count snapshots.
            combat.run.relics[r].counter += 1;
            let hand = combat.players[owner].hand.clone();
            for k in hand {
                combat.relic_upgrade_card(k);
            }
        },
        _ => {},
    },
    ..DEFAULT
};
