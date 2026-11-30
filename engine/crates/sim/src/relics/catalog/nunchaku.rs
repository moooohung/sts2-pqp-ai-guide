use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, ev| match hook {
        Hook::AfterCardPlayed => {
            // Nunchaku.AfterCardPlayed counts even the terminal attack,
            // but grants energy only while CombatManager.IsInProgress.
            if let Ev::Card(k) = ev
                && combat.cards[k as usize].owner == owner
                && combat.cards[k as usize].card_type == CardType::Attack
            {
                combat.run.relics[r].counter += 1;
                if !combat.is_over && combat.run.relics[r].counter % 10 == 0 {
                    combat.relic_gain_energy_for_owner(owner, 1);
                }
            }
        },
        _ => {},
    },
    ..DEFAULT
};
