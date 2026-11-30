use super::*;

pub(super) const HOOKS: RelicHooks = RelicHooks {
    late_osty_hp_lost: Some(|c, r, amount, target, dealer, props| {
        // Models/Relics/TheBoot.cs:26: AFTER block, Osty redirection and normal
        // HP-loss modifiers. Dealer is Owner.Creature or Owner.Osty, never an
        // unrelated party member; no card-source requirement.
        let owner = c.run.relics[r].owner;
        if target != owner && props.is_powered_attack() && (1..5).contains(&amount)
            && dealer.is_some_and(|d| d == owner || c.osty(owner) == Some(d)) {
            5
        } else { amount }
    }),
    ..DEFAULT
};
