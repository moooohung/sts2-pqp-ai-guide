use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    event: |combat, r, owner, hook, ev| match hook {
        Hook::AfterCardPlayed => {
            if let Ev::Card(k) = ev
                && !combat.is_over
                && combat.cards[k as usize].owner == owner
                && combat.cards[k as usize].card_type == CardType::Attack
            {
                combat.run.relics[r].flag2 = true;
            }
        },
        Hook::AfterTurnEnd if ev.is_player_side() => {
            combat.run.relics[r].flag1 = combat.run.relics[r].flag2;
            combat.run.relics[r].flag2 = false;
        },
        Hook::AfterEnergyReset if combat.players[owner].turn_number > 1 => {
            if !combat.run.relics[r].flag1 { combat.relic_gain_energy_for_owner(owner, 1); }
            combat.run.relics[r].flag1 = false;
            combat.run.relics[r].flag2 = false;
        },
        Hook::AfterCombatEnd => {
            combat.run.relics[r].flag1 = false;
            combat.run.relics[r].flag2 = false;
        },
        _ => {},
    },
    ..DEFAULT
};
