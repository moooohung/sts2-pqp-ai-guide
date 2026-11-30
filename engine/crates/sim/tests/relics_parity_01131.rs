//! Original 0.113.1 relic, potion and enchantment contracts.
use sts2_sim::{
    card::Card,
    combat::Combat,
    identity::EnchantmentId,
    relic::Relic,
    rng::Rng,
    run::{RunManager, RunOptions, mp::{Character, MpPhase, MpRun, PlayerSpec}},
    tables::{CardId, PotionId, RelicId},
};

fn enchanted(id: CardId, enchant: &str, amount: i32, instance: u32) -> Card {
    let mut card = Card::from_factory(id, false, instance).unwrap();
    assert!(card.apply_static_enchantment(enchant, amount));
    card
}

#[test]
fn goopy_growth_changes_the_playing_seats_permanent_defend() {
    // Goopy.AfterCardPlayed increments the played card's own DeckVersion.
    let mut run = RunManager::new(880024, RunOptions::default()).run_ctx().clone();
    run.deck = vec![enchanted(CardId::DefendIronclad, "Goopy", 1, 11)];
    run.relics.clear();
    run.potions = vec![None; 3];
    let mut c = Combat::new(run, 880024);
    c.add_player(80, 80, 3, 0, &[enchanted(CardId::DefendSilent, "Goopy", 1, 22)]);
    c.setup_encounter("CORPSE_SLUGS_NORMAL", &mut Rng::new(880024));
    c.start_combat();
    assert_eq!(c.fault, None);
    assert!(c.play_card(1, 0, None));
    let levels: Vec<_> = (0..2).map(|owner| c.player_deck(owner)[0].enchantments.iter()
        .find(|(id, _)| *id == EnchantmentId::Goopy).unwrap().1).collect();
    assert_eq!(levels, [1, 2]);
}

#[test]
fn zero_max_hp_bypasses_both_fairy_and_tail() {
    // Original relics-04: SetMaxHp(0) kills; Fairy and Lizard Tail stay unused.
    let mut snapshots = Vec::new();
    for fairy in [true, false] {
        let mut run = RunManager::new(880022, RunOptions::default()).run_ctx().clone();
        run.relics = vec![Relic::new(RelicId::LizardTail)];
        run.potions = vec![None; 3];
        if fairy { run.potions[1] = Some(PotionId::Fairyinabottle); }
        let mut c = Combat::new(run, 880022);
        c.add_player(80, 80, 3, 0, &[]);
        c.setup_encounter("CORPSE_SLUGS_NORMAL", &mut Rng::new(880022));
        c.start_combat();
        c.cr_mut(0).max_hp = 0;
        c.cr_mut(0).hp = 0;
        c.kill_creature(0);
        snapshots.push((c.run.potions[1], c.run.relics[0].flag1, c.cr(0).death_processed, c.is_over));
    }
    assert_eq!(snapshots, [(Some(PotionId::Fairyinabottle), false, true, false), (None, false, true, false)]);
}

#[test]
fn lethal_shears_outside_mp_combat_leave_one_hp_and_preserve_revivers() {
    // Original relics-01: 7 HP minus 16 outside MP combat ends at 1; Fairy and Tail unused.
    let specs = [PlayerSpec { net_id: 17, character: Character::Ironclad }, PlayerSpec { net_id: 31, character: Character::Silent }];
    let mut observations = Vec::new();
    for revivers in [false, true] {
        let mut run = MpRun::new("880019", &specs, 0).unwrap();
        run.phase = MpPhase::Map;
        let p = run.roster.player_mut(1).unwrap();
        p.deck.truncate(2);
        p.hp = 7;
        if revivers {
            let mut tail = Relic::new(RelicId::LizardTail);
            tail.owner = 1;
            p.relics.push(tail);
            p.potions[0] = Some(PotionId::Fairyinabottle);
        }
        let result = run.obtain_precarious_shears(31, 1);
        let p = run.roster.player(1).unwrap();
        observations.push((result, p.hp, p.deck.len(), p.potions[0], p.relics.iter().any(|r| r.id == RelicId::LizardTail && r.flag1)));
    }
    assert_eq!(observations, [(Ok(()), 1, 0, None, false), (Ok(()), 1, 0, Some(PotionId::Fairyinabottle), false)]);
}
