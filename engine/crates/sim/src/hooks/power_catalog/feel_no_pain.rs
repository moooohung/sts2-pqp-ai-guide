use super::*;

pub(super) const HOOKS: PowerHooks = PowerHooks {
    after_card_exhausted: Some(|combat, p, owner, card, _| {
        if combat.cards[card as usize].owner != owner {
            return;
        }
        let amount = combat.powers[p as usize].amount;
        combat.power_gain_unpowered_block(owner, amount);
    }),
    ..DEFAULT
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tables::CardId;

    #[test]
    fn feel_no_pain_gains_block_only_when_its_owner_exhausts_a_card() {
        let mut combat = crate::hooks::engine_tests::combat();
        combat.setup_encounter("SLUDGE_SPINNER_WEAK", &mut crate::rng::Rng::new(1));
        combat.start_combat();
        combat.creature_apply_power(1, PowerId::FeelNoPain, 3, Some(1), None, false, false);
        let ally_card = combat.new_card(0, CardId::AscendersBane, false).unwrap();
        let owner_card = combat.new_card(1, CardId::AscendersBane, false).unwrap();
        combat.fire_after_card_exhausted(ally_card);
        assert_eq!(combat.cr(1).block, 0);
        combat.fire_after_card_exhausted(owner_card);
        assert_eq!(combat.cr(1).block, 3);
    }
}
