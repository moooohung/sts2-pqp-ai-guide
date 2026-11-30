use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_damage_received: Some(|combat, p, owner, target, dealer, _, _, props| {
        // C# PersonalHivePower: Dazed for the dealing player (Osty's owner for Osty).
        let player = dealer.and_then(|d| if combat.players.is_player(d) { Some(d) } else { combat.cr(d).pet_owner });
        if let Some(player) = player
            && target == owner
            && props.is_powered_attack()
        {
            let amount = combat.powers[p as usize].amount.max(0);
            for _ in 0..amount {
                let _ = combat.create_card_in_pile(
                    player,
                    CardId::Dazed,
                    false,
                    PileKind::Draw,
                    PilePos::Random,
                );
            }
        }
    }),
    ..DEFAULT
};
