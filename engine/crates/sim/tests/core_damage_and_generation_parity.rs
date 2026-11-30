use sts2_sim::{
    card::CId,
    combat::{Combat, PileKind, PilePos},
    creature::Side,
    run::RunManager,
    tables::{CardId, MonsterKind, PowerId},
};

fn fight(party: bool) -> (Combat, CId) {
    let mut combat = Combat::new(RunManager::new(7, Default::default()).run_ctx().clone(), 1);
    if party {
        combat.add_player(80, 80, 3, 0, &[]);
    }
    let (enemy, ai) = combat.create_monster(MonsterKind::SludgeSpinner, 0);
    let enemy = combat.add_enemy(enemy, ai);
    combat.combat_started = true;
    (combat, enemy)
}

#[test]
fn exoskeleton_caps_poison_tick_before_hp_loss() {
    let (mut c, enemy) = fight(false);
    c.cr_mut(enemy).hp = 20;
    c.cr_mut(enemy).max_hp = 20;
    c.apply_power_to(enemy, PowerId::HardToKill, 9, Some(enemy)).unwrap();
    c.apply_power_to(enemy, PowerId::Poison, 12, Some(0)).unwrap();
    c.side = Side::Enemy;
    c.fire_after_side_turn_start(Side::Enemy);
    assert_eq!(c.fault, None);
    assert_eq!(c.cr(enemy).hp, 11);
    assert_eq!(c.power_amount(enemy, PowerId::Poison), 11);
}

#[test]
fn my_shinies_uses_the_card_owners_gold_and_upgrade_damage() {
    for (gold, upgraded, loss) in [(0, false, 2), (24, false, 2), (25, false, 4), (50, true, 9)] {
        let (mut c, enemy) = fight(true);
        c.run.gold = 250;
        c.players[1].gold = Some(gold);
        c.cr_mut(enemy).hp = 100;
        c.cr_mut(enemy).max_hp = 100;
        let card = c.new_card(1, CardId::MyShinies, upgraded).unwrap();
        c.execute_card_play(card, Some(enemy), false, false);
        assert_eq!(c.fault, None);
        assert_eq!(100 - c.cr(enemy).hp, loss);
    }
}

#[test]
fn fool_tarot_leaves_unplayable_cards_in_the_owners_hand() {
    let (mut c, _) = fight(true);
    let sadness = c.new_card(1, CardId::Sadness, false).unwrap();
    c.add_generated_card_by(sadness, PileKind::Hand, PilePos::Bottom, Some(1));
    let tarot = c.new_card(1, CardId::TheFool, false).unwrap();
    c.execute_card_play(tarot, None, false, false);
    assert_eq!(c.fault, None);
    assert_eq!(c.players[1].hand.as_slice(), &[sadness]);
}

#[test]
fn fatal_thorns_and_last_enemy_death_are_a_loss() {
    // Original 0.113.1 core-01: player dies, enemy dies, combat ends lost.
    let (mut c, enemy) = fight(false);
    c.cr_mut(0).hp = 1;
    c.cr_mut(enemy).hp = 1;
    c.apply_power_to(enemy, PowerId::Thorns, 1, Some(enemy)).unwrap();
    let strike = c.new_card(0, CardId::StrikeIronclad, false).unwrap();
    c.execute_card_play(strike, Some(enemy), false, false);
    c.check_combat_end();
    assert_eq!(c.fault, None);
    assert_eq!((c.cr(0).hp, c.cr(enemy).hp, c.is_over, c.won), (0, 0, true, false));
}

#[test]
fn ensemble_spends_one_stack_for_an_allys_replayed_card() {
    let (mut c, enemy) = fight(true);
    c.cr_mut(enemy).hp = 100;
    c.cr_mut(enemy).max_hp = 100;
    c.apply_power_to(1, PowerId::Ensemble, 3, Some(1)).unwrap();
    let strike = c.new_card(0, CardId::StrikeIronclad, false).unwrap();
    c.cards[strike as usize].replay = 1;
    c.execute_card_play(strike, Some(enemy), false, false);
    assert_eq!(c.fault, None);
    assert_eq!(c.cr(enemy).hp, 88);
    assert_eq!(c.power_amount(1, PowerId::Ensemble), 2);
}

#[test]
fn unmovable_counts_a_defend_with_adroit_as_one_prior_play() {
    let (mut c, _) = fight(true);
    c.apply_power_to(1, PowerId::Unmovable, 2, Some(1)).unwrap();
    let first = c.new_card(1, CardId::DefendIronclad, false).unwrap();
    c.cards[first as usize].enchantments.push((sts2_sim::identity::EnchantmentId::Adroit, 3));
    c.execute_card_play(first, None, false, false);
    assert_eq!(c.cr(1).block, 16);

    let second = c.new_card(1, CardId::DefendIronclad, false).unwrap();
    c.execute_card_play(second, None, false, false);
    assert_eq!(c.fault, None);
    assert_eq!(c.cr(1).block, 26);
}

#[test]
fn fool_tarot_balance_uses_the_0114_amounts() {
    for (up, doom, block, energy, damage) in [(false, 66, 20, 3, 7), (true, 81, 25, 4, 14)] {
        let (mut c, enemy) = fight(true);
        c.run.total_floor = 7;
        c.cr_mut(enemy).hp = 100;
        c.cr_mut(enemy).max_hp = 100;
        let before_energy = c.players[1].energy;
        for (id, target) in [
            (CardId::TheTower, Some(enemy)),
            (CardId::Death, Some(enemy)),
            (CardId::Temperance, None),
            (CardId::TheEmperor, None),
        ] {
            let card = c.new_card(1, id, up).unwrap();
            c.execute_card_play(card, target, false, false);
        }
        assert_eq!(c.fault, None);
        assert_eq!(c.power_amount(enemy, PowerId::Doom), doom);
        assert_eq!(c.cr(1).block, block);
        assert_eq!(c.players[1].energy - before_energy, energy);
        assert_eq!(100 - c.cr(enemy).hp, damage);
    }
}

#[test]
fn the_sun_adds_two_soot_to_the_owners_draw_pile_after_drawing() {
    let (mut c, _) = fight(true);
    let tarot = c.new_card(1, CardId::TheSun, false).unwrap();
    c.execute_card_play(tarot, None, false, false);
    assert_eq!(c.fault, None);
    assert_eq!(c.players[1].draw.len(), 2);
    assert!(c.players[1].draw.iter().all(|&k| c.cards[k as usize].id == CardId::Soot));
    assert!(c.players[1].hand.is_empty());
    assert!(c.players[0].draw.is_empty());
}

#[test]
fn hierophant_generates_undiscounted_colorless_cards_for_its_owner() {
    let (mut c, _) = fight(true);
    c.run.all_cards_unlocked = Some(true);
    let tarot = c.new_card(1, CardId::TheHierophant, true).unwrap();
    c.execute_card_play(tarot, None, false, false);
    assert_eq!(c.fault, None);
    assert_eq!(c.players[1].hand.len(), 4);
    assert!(c.players[0].hand.is_empty());
    for &k in &c.players[1].hand {
        let card = &c.cards[k as usize];
        assert_eq!(card.local_energy_cost(), card.original_cost);
    }
}

#[test]
fn upgraded_mythic_form_generates_an_unupgraded_tarot_for_its_owner() {
    use sts2_sim::{hooks::Ev, tables::Hook};
    let (mut c, _) = fight(true);
    let base = c.new_card(1, CardId::MythicFormCard, false).unwrap();
    let upgraded = c.new_card(1, CardId::MythicFormCard, true).unwrap();
    assert!(c.cards[base as usize].is_ethereal());
    assert!(!c.cards[upgraded as usize].is_ethereal());
    c.execute_card_play(upgraded, None, false, false);
    c.fire(Hook::BeforeHandDraw, Ev::Creature(1), None);
    assert_eq!(c.fault, None);
    assert_eq!(c.players[1].hand.len(), 1);
    assert!(!c.cards[c.players[1].hand[0] as usize].upgraded);
    assert!(c.players[0].hand.is_empty());
}

#[test]
fn power_potion_can_offer_mythic_form_to_a_fool() {
    // MythicForm.cs (0.114.0) dropped its combat-generation veto.
    let offered = (0..500).any(|seed| {
        let (mut c, _) = fight(true);
        c.run.all_cards_unlocked = Some(true);
        c.set_character_pool(1, sts2_sim::character::Character::Fool).unwrap();
        c.players[1].character = Some(sts2_sim::character::Character::Fool);
        c.run.rngs.combat_card_generation = sts2_sim::rng::Rng::new(seed);
        c.potion_effect_for_player(1, sts2_sim::tables::PotionId::Powerpotion, Some(1));
        assert_eq!(c.fault, None);
        c.choice_options.iter().any(|&q| c.cards[q as usize].id == CardId::MythicFormCard)
    });
    assert!(offered);
}

#[test]
fn blot_out_the_sky_generates_a_free_shoot_for_a_non_fool() {
    use sts2_sim::{character::Character, tables::{card_info, CardTag}};
    let (mut c, _) = fight(true);
    c.run.all_cards_unlocked = Some(true);
    c.players[1].character = Some(Character::Ironclad);
    let card = c.new_card(1, CardId::BlotOutTheSky, false).unwrap();
    c.execute_card_play(card, None, false, false);
    assert_eq!(c.fault, None);
    assert_eq!(c.players[1].hand.len(), 1);
    let shot = c.players[1].hand[0];
    assert!(card_info(c.cards[shot as usize].id, false).unwrap().tags.contains(&CardTag::Shoot));
    assert_eq!(c.modified_card_cost_readonly(1, shot), Ok(0));
    assert!(c.players[0].hand.is_empty());
}

#[test]
fn quietus_arrow_returns_to_its_owner_when_the_shot_kills() {
    let (mut c, enemy) = fight(true);
    c.cr_mut(enemy).hp = 1;
    c.gain_arrow_slot(1);
    let available = c.available_arrows(1);
    c.apply_power_to(1, PowerId::Quietus, 2, Some(1)).unwrap();
    let shot = c.new_card(1, CardId::FoolishShot, false).unwrap();
    c.execute_card_play(shot, Some(enemy), false, false);
    assert_eq!(c.fault, None);
    assert!(c.cr(enemy).is_dead());
    assert_eq!(c.available_arrows(1), available);
}

#[test]
fn growth_blocks_and_transforms_one_sadness_into_an_upgraded_clone() {
    let (mut c, _) = fight(true);
    for _ in 0..2 {
        let sadness = c.new_card(1, CardId::Sadness, false).unwrap();
        c.players[1].hand.push(sadness);
    }
    let growth = c.new_card(1, CardId::Growth, true).unwrap();
    c.execute_card_play(growth, None, false, false);
    assert_eq!(c.fault, None);
    assert_eq!(c.cr(1).block, 11);
    let hand: Vec<_> = c.players[1].hand.iter().map(|&k| &c.cards[k as usize]).collect();
    assert_eq!(hand.len(), 2);
    assert_eq!(hand.iter().filter(|card| card.id == CardId::Sadness).count(), 1);
    assert!(hand.iter().any(|card| card.id == CardId::Growth && card.upgraded));
}

#[test]
fn upgraded_florescence_turns_a_hand_card_into_a_twenty_five_damage_shot() {
    let (mut c, enemy) = fight(true);
    c.cr_mut(enemy).hp = 100;
    c.gain_arrow_slot(1);
    let defend = c.new_card(1, CardId::DefendIronclad, false).unwrap();
    c.players[1].hand.push(defend);
    let florescence = c.new_card(1, CardId::Florescence, true).unwrap();
    c.execute_card_play(florescence, None, false, false);
    if c.pending_choice.is_some() {
        assert!(c.resolve_pending_choice(Some(0)));
    }
    let shot = c.players[1].hand[0];
    assert_eq!(c.cards[shot as usize].id, CardId::TheShot);
    c.execute_card_play(shot, Some(enemy), false, false);
    assert_eq!(c.fault, None);
    assert_eq!(c.cr(enemy).hp, 75);
    assert!(c.players[1].exhaust.contains(&shot));
}

#[test]
fn ki_verse_does_not_replay_ki_but_still_replays_wah() {
    let (mut c, enemy) = fight(true);
    c.cr_mut(enemy).hp = 100;
    c.apply_power_to(1, PowerId::KiVerse, 1, Some(1)).unwrap();
    let ki = c.new_card(1, CardId::KiRest, false).unwrap();
    c.execute_card_play(ki, None, false, false);
    assert_eq!(c.power_amount(1, PowerId::EnergyNextTurn), 4);
    assert_eq!(c.power_amount(1, PowerId::KiVerse), 1);
    let wah = c.new_card(1, CardId::WahSweep, false).unwrap();
    c.execute_card_play(wah, None, false, false);
    assert_eq!(c.fault, None);
    assert_eq!(c.cr(enemy).hp, 84);
    assert_eq!(c.power_amount(1, PowerId::KiVerse), 0);
}

#[test]
fn tune_upgrades_one_hand_card_on_the_owners_first_ki_play_only() {
    let (mut c, _) = fight(true);
    let tune = c.new_card(1, CardId::TuneCard, false).unwrap();
    c.execute_card_play(tune, None, false, false);
    assert_eq!(c.power_amount(1, PowerId::Tune), 1);
    let defends: Vec<_> = (0..3).map(|_| c.new_card(1, CardId::DefendIronclad, false).unwrap()).collect();
    c.players[1].hand.extend(defends.iter().copied());
    for _ in 0..2 {
        let ki = c.new_card(1, CardId::KiRest, false).unwrap();
        c.execute_card_play(ki, None, false, false);
        assert_eq!(c.fault, None);
        assert_eq!(defends.iter().filter(|&&k| c.cards[k as usize].upgraded).count(), 1);
    }
    // Another player's Ki card is not the owner's first Ki play.
    let (mut c, _) = fight(true);
    c.apply_power_to(1, PowerId::Tune, 1, Some(1)).unwrap();
    let defend = c.new_card(1, CardId::DefendIronclad, false).unwrap();
    c.players[1].hand.push(defend);
    let ki = c.new_card(0, CardId::KiRest, false).unwrap();
    c.execute_card_play(ki, None, false, false);
    assert_eq!(c.fault, None);
    assert!(!c.cards[defend as usize].upgraded);
}

#[test]
fn timber_uses_one_gigantification_charge_for_both_hits() {
    let (mut c, target) = fight(true);
    let (enemy, ai) = c.create_monster(MonsterKind::SludgeSpinner, 0);
    let survivor = c.add_enemy(enemy, ai);
    c.cr_mut(target).hp = 50;
    c.cr_mut(survivor).hp = 100;
    c.apply_power_to(1, PowerId::Gigantification, 1, Some(1)).unwrap();

    let timber = c.new_card(1, CardId::Timber, false).unwrap();
    c.execute_card_play(timber, Some(target), false, false);

    assert_eq!(c.fault, None);
    assert!(c.cr(target).is_dead());
    assert_eq!(c.cr(survivor).hp, 10);
    assert_eq!(c.power_amount(1, PowerId::Gigantification), 0);
}

#[test]
fn wah_blast_autoplayed_by_cho_chorus_hits_twice() {
    let (mut c, enemy) = fight(true);
    c.cr_mut(enemy).hp = 100;
    let blast = c.new_card(1, CardId::WahBlast, false).unwrap();
    c.players[1].hand.push(blast);
    let chorus = c.new_card(1, CardId::ChoChorus, false).unwrap();
    c.execute_card_play(chorus, None, false, false);
    assert_eq!(c.fault, None);
    assert_eq!(c.cr(1).block, 14);
    assert_eq!(c.cr(enemy).hp, 72);
}

/// A primary enemy and its Minion: killing the primary kills the Minion.
fn add_primary_and_minion(c: &mut Combat) -> (CId, CId) {
    let mut add = |c: &mut Combat| {
        let (enemy, ai) = c.create_monster(MonsterKind::SludgeSpinner, 0);
        c.add_enemy(enemy, ai)
    };
    let (primary, minion) = (add(c), add(c));
    c.cr_mut(primary).hp = 1;
    c.cr_mut(minion).hp = 100;
    c.apply_power_to(minion, PowerId::Minion, 1, Some(minion)).unwrap();
    (primary, minion)
}

#[test]
fn wah_blast_damages_every_enemy_before_its_kill_batch() {
    // DamageCmd.Attack(..).TargetingAllOpponents: each hit is one CreatureCmd.Damage over
    // every target, so the Minion is hit before the primary's death takes it down.
    let (mut c, first) = fight(true);
    c.cr_mut(first).hp = 1;
    let (_, minion) = add_primary_and_minion(&mut c);
    let blast = c.new_card(1, CardId::WahBlast, false).unwrap();
    c.execute_card_play(blast, None, false, false);
    assert_eq!(c.fault, None);
    assert!(c.cr(minion).is_dead());
    assert_eq!(c.player_damage_dealt[1], 1 + 1 + 14);
}

#[test]
fn timber_on_kill_hit_damages_every_enemy_before_its_kill_batch() {
    // Timber.cs: the on-kill CreatureCmd.Damage(targets) applies every target, runs every
    // callback, then kills the batch.
    let (mut c, target) = fight(true);
    c.cr_mut(target).hp = 20;
    let (_, minion) = add_primary_and_minion(&mut c);
    let timber = c.new_card(1, CardId::Timber, false).unwrap();
    c.execute_card_play(timber, Some(target), false, false);
    assert_eq!(c.fault, None);
    assert!(c.cr(minion).is_dead());
    assert_eq!(c.player_damage_dealt[1], 20 + 1 + 30);
}

#[test]
fn player_killed_by_thorns_during_timber_loses_its_powers_at_once() {
    // An AttackContext does not set IsAttacking, so the owner's death in Thorns'
    // BeforeDamageReceived removes Envenom before Timber's own hit is dealt.
    let (mut c, target) = fight(true);
    c.cr_mut(target).hp = 100;
    c.apply_power_to(target, PowerId::Thorns, 5, Some(target)).unwrap();
    c.apply_power_to(1, PowerId::Envenom, 2, Some(1)).unwrap();
    c.cr_mut(1).hp = 1;
    let timber = c.new_card(1, CardId::Timber, false).unwrap();
    c.execute_card_play(timber, Some(target), false, false);
    assert_eq!(c.fault, None);
    assert!(c.cr(1).is_dead());
    assert_eq!(c.cr(target).hp, 80);
    assert!(!c.has_power(target, PowerId::Poison));
    assert!(c.cr(1).power_list().is_empty());
}

#[test]
fn the_hanged_man_kills_its_owner_outside_an_attack() {
    // TheHangedMan.cs: a plain CreatureCmd.Damage on the owner, so its death removes its
    // powers at once and the following PowerCmd.Apply<ExtraTurnPower> stays on it.
    let (mut c, _) = fight(true);
    c.cr_mut(1).hp = 1;
    c.apply_power_to(1, PowerId::Strength, 2, Some(1)).unwrap();
    let tarot = c.new_card(1, CardId::TheHangedMan, false).unwrap();
    c.execute_card_play(tarot, None, false, false);
    assert_eq!(c.fault, None);
    assert!(c.cr(1).is_dead());
    assert!(!c.has_power(1, PowerId::Strength));
    assert_eq!(c.power_amount(1, PowerId::Ambergris), 1);
}

#[test]
fn player_killed_by_its_own_burn_or_toxic_at_turn_end_loses_powers_and_hooks_at_once() {
    // Burn.cs/Toxic.cs OnTurnEndInHand: a plain CreatureCmd.Damage (owner dealer, card
    // source). No AttackCommand, so the owner is not IsAttacking: CreatureCmd.Kill removes
    // its powers and deactivates its hooks at once, and no attack hook fires.
    for id in [CardId::Burn, CardId::Toxic] {
        let (mut c, _) = fight(true);
        c.cr_mut(1).hp = 1;
        c.apply_power_to(1, PowerId::Strength, 2, Some(1)).unwrap();
        let status = c.new_card(1, id, false).unwrap();
        c.players[1].hand.push(status);
        c.card_turn_end_in_hand(status, 1);
        assert_eq!(c.fault, None, "{id:?}");
        assert!(c.cr(1).is_dead(), "{id:?}");
        assert!(c.cr(1).power_list().is_empty(), "{id:?}");
        assert!(!c.players[1].hooks_active, "{id:?}");
        assert!(c.attack_stack.is_empty(), "{id:?}");
        assert!(c.hist.attacked_this_turn.is_empty(), "{id:?}");
        assert!(!c.cr(0).is_dead());
    }
}

#[test]
fn rain_shot_impales_before_its_attack_context_runs_after_attack() {
    // RainShot.cs: ArrowCmd.ImpaleTarget (and Explosive Arrows' AfterArrowImpaled) runs
    // inside the AttackContext, so Skittish's AfterAttack block comes after the explosion.
    let (mut c, enemy) = fight(false);
    c.cr_mut(enemy).max_hp = 100;
    c.cr_mut(enemy).hp = 100;
    c.cr_mut(enemy).block = 0;
    c.apply_power_to(enemy, PowerId::Skittish, 5, Some(enemy)).unwrap();
    c.apply_power_to(0, PowerId::ExplosiveArrows, 8, Some(0)).unwrap();
    c.gain_arrow_slot(0);
    let shot = c.new_card(0, CardId::RainShot, false).unwrap();
    c.execute_card_play(shot, Some(enemy), false, false);
    assert_eq!(c.fault, None);
    assert_eq!(c.cr(enemy).hp, 100 - 12 - 8);
    assert_eq!(c.cr(enemy).block, 5);
}

#[test]
fn buffer_is_spent_after_before_damage_received() {
    // CreatureCmd.Damage dry-runs Buffer before Thorns' BeforeDamageReceived and spends it
    // in ApplyDamageResults, so Thorns' recoil on a self-hit is also absorbed.
    let (mut c, _) = fight(false);
    c.cr_mut(0).hp = 50;
    c.apply_power_to(0, PowerId::Thorns, 3, Some(0)).unwrap();
    c.apply_power_to(0, PowerId::Buffer, 1, Some(0)).unwrap();
    c.deal_damage(Some(0), 0, 10, sts2_sim::combat::Props::MOVE);
    assert_eq!(c.fault, None);
    assert_eq!(c.cr(0).hp, 50);
    assert!(!c.has_power(0, PowerId::Buffer));
}

#[test]
fn the_fool_sorts_the_hand_by_combat_resolved_costs() {
    // StableShuffle sorts with CardModel.CompareTo over EnergyCost.GetResolved: under
    // Corruption every Defend costs 0, so hand order, not printed cost, decides the plays.
    let left_in_hand = |pricier: usize| {
        let (mut c, _) = fight(false);
        c.apply_power_to(0, PowerId::Corruption, 1, Some(0)).unwrap();
        let defends: Vec<_> = (0..3).map(|_| c.new_card(0, CardId::DefendIronclad, false).unwrap()).collect();
        c.cards[defends[pricier] as usize].set_energy_cost(2, sts2_sim::card::CostExpiry::Combat, false);
        c.players[0].hand.extend(defends.iter().copied());
        let tarot = c.new_card(0, CardId::TheFool, false).unwrap();
        c.execute_card_play(tarot, None, false, false);
        assert_eq!(c.fault, None);
        assert_eq!(c.players[0].hand.len(), 1);
        defends.iter().position(|k| c.players[0].hand.contains(k)).unwrap()
    };
    assert_eq!(left_in_hand(0), left_in_hand(2));
}

#[test]
fn adroit_bounce_uses_only_stretch_present_before_the_play() {
    for prior in [0, 5] {
        let (mut c, _) = fight(true);
        if prior > 0 {
            c.apply_power_to(1, PowerId::Stretch, prior, Some(1)).unwrap();
        }
        let bounce = c.new_card(1, CardId::Bounce, false).unwrap();
        c.cards[bounce as usize].enchantments.push((sts2_sim::identity::EnchantmentId::Adroit, 3));
        c.execute_card_play(bounce, None, false, false);
        assert_eq!(c.fault, None);
        assert_eq!(c.cr(1).block, 3 + prior);
        assert_eq!(c.power_amount(1, PowerId::Stretch), 8);
    }
}

#[test]
fn generated_status_triggers_only_its_creator_smokestack_and_trash_to_treasure() {
    let (mut c, enemy) = fight(true);
    c.add_orb_slots(0, 3);
    c.apply_power_to(0, PowerId::Smokestack, 3, Some(0)).unwrap();
    c.apply_power_to(0, PowerId::TrashToTreasure, 1, Some(0)).unwrap();
    let hp = c.cr(enemy).hp;
    let orb_draws = c.run.rngs.combat_orbs.counter;
    let ally_status = c.new_card(0, CardId::Dazed, false).unwrap();
    c.add_generated_card_by(ally_status, PileKind::Discard, PilePos::Bottom, Some(1));
    assert_eq!(c.cr(enemy).hp, hp);
    assert_eq!(c.run.rngs.combat_orbs.counter, orb_draws);
    let owner_status = c.new_card(1, CardId::Dazed, false).unwrap();
    c.add_generated_card_by(owner_status, PileKind::Discard, PilePos::Bottom, Some(0));
    assert_eq!(c.fault, None);
    assert_eq!(c.cr(enemy).hp, hp - 3);
    assert_eq!(c.run.rngs.combat_orbs.counter, orb_draws + 1);
}

#[test]
fn outrage_gives_generated_card_bonuses_to_the_caster_not_the_copy_recipient() {
    let (mut c, enemy) = fight(true);
    for seat in [0, 1] {
        c.apply_power_to(seat, PowerId::Arsenal, 2, Some(seat)).unwrap();
        c.apply_power_to(seat, PowerId::PillarOfCreation, 3, Some(seat)).unwrap();
    }
    c.cr_mut(enemy).hp = 100;
    let card = c.new_card(0, CardId::Outrage, false).unwrap();
    c.execute_card_play(card, Some(enemy), false, false);
    assert_eq!(c.fault, None);
    assert_eq!(c.players[1].discard.iter().filter(|&&k| c.cards[k as usize].id == CardId::Outrage).count(), 1);
    assert_eq!(c.hist.generated_by_creator[..2], [2, 0]);
    assert_eq!((c.power_amount(0, PowerId::Strength), c.cr(0).block), (4, 6));
    assert_eq!((c.power_amount(1, PowerId::Strength), c.cr(1).block), (0, 0));
}
