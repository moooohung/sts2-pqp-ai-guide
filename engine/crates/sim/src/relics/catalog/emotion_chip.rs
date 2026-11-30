use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, ev| match hook {
        Hook::AfterPlayerTurnStart => {
            // EmotionChip.cs LostHpInPreviousTurn / AfterPlayerTurnStart;
            // CombatHistoryEntry.HappenedLastPlayerTurn ignores side/round.
            // EmotionChip.cs:41 Status = Normal before the check.
            combat.run.relics[r].flag1 = false;
            let previous = combat.players[owner].turn_number - 1;
            if combat.hist.damage_received_turns.iter().any(|&(receiver, turn, blocked)|
                receiver == owner && turn == previous && !blocked) {
                // EmotionChip.cs:54 calls OrbCmd.Passive(countAffectedByHooks:
                // true), unlike r7 orb.on_passive. GoldPlatedCables therefore
                // repeats the front orb. Seven-corpus gate checks this path;
                // no new first differences were observed in ebf5494.
                let count = combat.players[owner].orbs.orbs.len();
                for i in 0..count { combat.orb_passive_at(owner, i); }
            }
        },
        // EmotionChip's other hooks only set Status; `flag1` = Active (projected by D):
        // in-progress positive UnblockedDamage to Owner (EmotionChip.cs:21-36).
        Hook::AfterDamageReceived => {
            if let Ev::Damage { target, amount, .. } = ev && !combat.is_over && target == owner && amount > 0 {
                combat.run.relics[r].flag1 = true;
            }
        },
        Hook::AfterCombatEnd => combat.run.relics[r].flag1 = false,
        _ => {},
    },
    ..DEFAULT
};
