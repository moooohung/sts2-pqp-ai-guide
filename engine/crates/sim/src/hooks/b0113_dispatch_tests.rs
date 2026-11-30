//! 0.113.0 combat dispatch: Wuppy pre-block redirect, owner NonCombatGeneration
//! routing and Byrdpip's SwoopsPlayed counter.
use super::*;
use super::engine_tests::combat;
use crate::{relic::Relic, rng::Rng};

fn setup(owner: CId, id: RelicId) -> Combat {
    let mut c = combat();
    let mut r = Relic::new(id); r.owner = owner; c.run.relics.push(r);
    c.setup_encounter("CORPSE_SLUGS_NORMAL", &mut Rng::new(1));
    c
}

#[test]
fn wuppy_takes_powered_hits_on_its_owner_before_block_and_only_overkill_continues() {
    for owner in 0..4 {
        let mut c = setup(owner, RelicId::Anchor);
        let r = c.run.relics.len() - 1;
        c.run.relics[r].counter = 5; c.run.relics[r].counter2 = 60;
        let w = c.summon_wuppy(owner, r).unwrap();
        assert_eq!((c.cr(w).hp, c.cr(w).max_hp, c.wuppy(owner)), (5, 60, Some(w)));
        let enemy = c.enemies[0];
        let hp = c.cr(owner).hp;
        c.cr_mut(owner).block = 4;
        // CreatureCmd.cs:314-329: 9 damage, Wuppy loses 5, the 4 overkill meets block.
        c.deal_damage(Some(enemy), owner, 9, Props::MOVE);
        assert!(c.cr(w).is_dead());
        assert_eq!((c.cr(owner).hp, c.cr(owner).block), (hp, 0));
        // WuppysLoyaltyPower keeps the dead pet; it no longer redirects.
        assert_eq!(c.wuppy(owner), Some(w));
        c.deal_damage(Some(enemy), owner, 3, Props::MOVE);
        assert_eq!(c.cr(owner).hp, hp - 3);
        assert!(c.fault.is_none());
    }
}

#[test]
fn imbalanced_is_not_fully_blocked_when_osty_absorbs_the_unblocked_rest() {
    // CreatureCmd.GetDamageResults decides WasFullyBlocked from the unblocked amount before
    // DieForYouPower redirects it: 15 into 10 block sends 5 to Osty, the owner loses no HP,
    // and ImbalancedPower does not stun. A 10-damage hit into the same block does.
    for osty in [false, true] {
        let mut c = setup(0, RelicId::Anchor);
        let e = c.enemies[0];
        c.apply_power_to(e, PowerId::Imbalanced, 1, Some(e));
        if osty { c.summon_osty(0, 5).unwrap(); }
        c.cr_mut(0).block = 10;
        let hp = c.cr(0).hp;
        c.deal_damage(Some(e), 0, if osty { 15 } else { 10 }, Props::MOVE);
        assert_eq!((c.cr(0).hp, c.cr(0).block), (hp, 0), "osty {osty}");
        let stunned = c.cr(e).ai.as_ref().unwrap().current == crate::monster::STUNNED;
        assert_eq!(stunned, !osty, "osty {osty}");
        assert!(c.fault.is_none(), "osty {osty}: {:?}", c.fault);
    }
}

#[test]
fn direct_wuppy_kill_resolves_owner_death_before_party_defeat() {
    // CreatureCmd.Damage kills Wuppy, a DieForYou Osty and their owner in one Kill batch
    // (CreatureCmd.cs:499); LizardTail.ShouldDieLate runs before the all-players-dead check.
    for osty in [false, true] {
        for tail in [false, true] {
            let mut c = setup(0, RelicId::Anchor);
            let r = c.run.relics.len() - 1;
            c.run.relics[r].counter = 5; c.run.relics[r].counter2 = 60;
            let w = c.summon_wuppy(0, r).unwrap();
            let o = osty.then(|| c.summon_osty(0, 3).unwrap());
            if tail {
                let mut t = Relic::new(RelicId::LizardTail); t.owner = 0; c.run.relics.push(t);
            }
            for seat in 1..4 {
                c.players[seat].potions = Some(vec![]);
                c.deal_damage(None, seat, 999, Props::UNPOWERED.or(Props::UNBLOCKABLE));
            }
            assert!(!c.is_over);
            c.cr_mut(0).block = 0;
            c.deal_damage(Some(c.enemies[0]), 0, 999, Props::MOVE);
            assert!(c.cr(w).is_dead() && c.cr(w).death_processed, "osty {osty} tail {tail}");
            if let Some(o) = o { assert!(c.cr(o).is_dead() && c.cr(o).death_processed, "tail {tail}"); }
            if tail {
                assert_eq!(c.cr(0).hp, 25, "osty {osty}");
                assert!(!c.is_over, "osty {osty}");
                assert!(c.run.relics.iter().find(|r| r.id == RelicId::LizardTail).unwrap().flag1);
            } else {
                assert_eq!(c.cr(0).hp, 0, "osty {osty}");
                assert!(c.is_over && !c.won, "osty {osty}");
            }
            assert!(c.fault.is_none(), "osty {osty} tail {tail}: {:?}", c.fault);
        }
    }
}

#[test]
fn seat_two_lizard_tail_survives_an_attack_that_kills_seat_one_and_its_wuppy() {
    let mut c = setup(1, RelicId::Anchor);
    let r = c.run.relics.len() - 1;
    c.run.relics[r].counter = 5; c.run.relics[r].counter2 = 60;
    let w = c.summon_wuppy(1, r).unwrap();
    for seat in 1..4 { c.players[seat].potions = Some(vec![]); }
    let mut tail = Relic::new(RelicId::LizardTail); tail.owner = 2; c.run.relics.push(tail);
    c.monster_attack_players(c.enemies[0], 999, 1);
    assert!(c.cr(w).is_dead());
    for seat in [0, 1, 3] { assert_eq!(c.cr(seat).hp, 0); }
    assert_eq!(c.cr(2).hp, 25);
    assert!(c.run.relics.last().unwrap().flag1);
    assert!(!c.is_over);
    assert!(c.fault.is_none(), "{:?}", c.fault);
}

#[test]
fn every_seat_summons_a_dead_wuppy_with_its_loyalty_power() {
    // Original 0.113.0 DLL, 4 seats, seed 20261008020015: each seat's Wuppy died earlier
    // (CurrentHp 0) and is summoned again with WUPPYS_LOYALTY_POWER 1, although the first
    // seat's loyalty already refuses hits on dead creatures.
    let mut c = combat();
    for owner in 0..4 {
        let mut r = Relic::new(RelicId::Wuppy); r.owner = owner; r.counter = 0; r.counter2 = 60; r.flag2 = true;
        c.run.relics.push(r);
    }
    c.setup_encounter("CORPSE_SLUGS_NORMAL", &mut Rng::new(1));
    for owner in 0..4 {
        let r = c.run.relics.iter().position(|r| r.id == RelicId::Wuppy && r.owner == owner).unwrap();
        let w = c.summon_wuppy(owner, r).unwrap();
        assert_eq!((c.cr(w).hp, c.cr(w).max_hp), (0, 60), "seat {owner}");
        assert_eq!(c.power_amount(w, PowerId::WuppysLoyalty), 1, "seat {owner}");
        assert_eq!(c.wuppy(owner), Some(w));
    }
    assert!(c.fault.is_none());
}

#[test]
fn wuppy_relic_hp_equals_its_combat_wuppy_after_every_hp_change() {
    // Wuppy.cs:142-150: AfterCurrentHpChanged copies CombatWuppy.CurrentHp into the relic.
    let mut c = combat();
    let mut relic = Relic::new(RelicId::Wuppy);
    relic.counter = 47; relic.counter2 = 60; relic.flag2 = true;
    c.run.relics.push(relic);
    let r = c.run.relics.len() - 1;
    c.setup_encounter("CORPSE_SLUGS_NORMAL", &mut Rng::new(1));
    let w = c.summon_wuppy(0, r).unwrap();
    let enemy = c.enemies[0];
    let mirrored = |c: &Combat, step: &str| assert_eq!(c.run.relics[r].counter, c.cr(w).hp, "{step}");
    // Seed 1004 Ironclad, frame 61: four 2-damage hits take the pet from 47 to 39.
    for hit in 0..4 {
        c.deal_damage(Some(enemy), 0, 2, Props::MOVE);
        mirrored(&c, &format!("hit {hit}"));
    }
    assert_eq!(c.cr(w).hp, 39);
    c.cr_mut(0).block = 50;
    c.deal_damage(Some(enemy), 0, 5, Props::MOVE);
    mirrored(&c, "owner block");
    c.deal_damage(None, w, 3, Props::UNPOWERED);
    mirrored(&c, "direct unpowered");
    c.heal(w, 4);
    mirrored(&c, "heal");
    c.set_current_hp(w, 20);
    mirrored(&c, "set current hp");
    c.deal_damage(Some(enemy), 0, 99, Props::MOVE);
    assert!(c.cr(w).is_dead());
    mirrored(&c, "death");
    assert!(c.fault.is_none(), "{:?}", c.fault);
}

#[test]
fn owner_result_precedes_the_wuppy_and_a_direct_pet_hit_gives_the_owner_a_block_result() {
    // CreatureCmd.GetDamageResults (0.114.0): DamageResults.AllResults yields the original
    // target, then blockRedirect, then the Wuppy preBlockRedirect.
    let mut c = combat();
    let mut relic = Relic::new(RelicId::Wuppy);
    relic.counter = 5; relic.counter2 = 60; relic.flag2 = true;
    c.run.relics.push(relic);
    let r = c.run.relics.len() - 1;
    c.setup_encounter("CORPSE_SLUGS_NORMAL", &mut Rng::new(1));
    let w = c.summon_wuppy(0, r).unwrap();
    let enemy = c.enemies[0];
    c.cr_mut(0).block = 3;
    let hp = c.cr(0).hp;
    let start = c.hist.damage.len();
    c.deal_damage(Some(enemy), 0, 10, Props::MOVE);
    let order: Vec<_> = c.hist.damage[start..].iter().map(|d| d.target).collect();
    assert_eq!(order, [0, w]);
    assert!(c.cr(w).is_dead());
    assert_eq!((c.cr(0).hp, c.cr(0).block), (hp - 2, 0));

    let mut c = combat();
    let mut relic = Relic::new(RelicId::Wuppy);
    relic.counter = 40; relic.counter2 = 60; relic.flag2 = true;
    c.run.relics.push(relic);
    let r = c.run.relics.len() - 1;
    c.setup_encounter("CORPSE_SLUGS_NORMAL", &mut Rng::new(1));
    let w = c.summon_wuppy(0, r).unwrap();
    c.cr_mut(0).block = 5;
    let start = c.hist.damage.len();
    c.deal_damage(None, w, 3, Props::UNPOWERED);
    let order: Vec<_> = c.hist.damage[start..].iter().map(|d| d.target).collect();
    assert_eq!(order, [w, 0]);
    assert_eq!((c.cr(w).hp, c.cr(0).block), (40, 2));
    assert!(c.fault.is_none(), "{:?}", c.fault);
}

#[test]
fn wuppy_ignores_unpowered_damage_and_other_seats() {
    let mut c = setup(1, RelicId::Anchor);
    let r = c.run.relics.len() - 1;
    c.run.relics[r].counter = 30; c.run.relics[r].counter2 = 60;
    let w = c.summon_wuppy(1, r).unwrap();
    let enemy = c.enemies[0];
    let (hp0, hp1) = (c.cr(0).hp, c.cr(1).hp);
    c.deal_damage(Some(enemy), 0, 6, Props::MOVE);
    c.deal_damage(Some(enemy), 1, 2, Props::UNPOWERED);
    assert_eq!((c.cr(0).hp, c.cr(1).hp, c.cr(w).hp), (hp0 - 6, hp1 - 2, 30));
    assert!(c.fault.is_none());
}

#[test]
fn delicate_frond_draws_from_owner_noncombat_generation_and_fails_closed_without_it() {
    let mut c = setup(1, RelicId::DelicateFrond);
    c.run.all_cards_unlocked = Some(true);
    for seat in 0..4 { c.players[seat].character = Some(crate::character::Character::Ironclad); }
    c.players[1].potions = Some(vec![None; 3]);
    let (potion, niche) = (c.run.rngs.combat_potion_generation.counter, c.run.rngs.niche.counter);
    c.fire_relics(Hook::BeforeCombatStart, Ev::None);
    assert!(c.fault.is_some(), "absent owner stream must refuse");
    let mut c = setup(1, RelicId::DelicateFrond);
    c.run.all_cards_unlocked = Some(true);
    for seat in 0..4 { c.players[seat].character = Some(crate::character::Character::Ironclad); }
    c.players[1].potions = Some(vec![None; 3]);
    c.players[1].non_combat_generation_rng = Some(Rng::new(77));
    c.fire_relics(Hook::BeforeCombatStart, Ev::None);
    assert!(c.fault.is_none());
    // DelicateFrond.cs:14: two draws (rarity, item) per filled slot.
    assert_eq!(c.players[1].non_combat_generation_rng.as_ref().unwrap().counter, 6);
    assert_eq!((c.run.rngs.combat_potion_generation.counter, c.run.rngs.niche.counter), (potion, niche));
}

#[test]
fn byrdpip_counts_only_its_owners_byrd_swoops_up_to_six() {
    for owner in 0..4 {
        let mut c = setup(owner, RelicId::Byrdpip);
        let other = (owner + 1) % 4;
        let theirs = c.new_card(other, CardId::ByrdSwoop, false).unwrap();
        let strike = c.new_card(owner, CardId::StrikeIronclad, false).unwrap();
        c.fire_relics(Hook::AfterCardPlayed, Ev::Card(theirs));
        c.fire_relics(Hook::AfterCardPlayed, Ev::Card(strike));
        assert_eq!(c.run.relics[0].counter, 0);
        let swoop = c.new_card(owner, CardId::ByrdSwoop, false).unwrap();
        for _ in 0..8 { c.fire_relics(Hook::AfterCardPlayed, Ev::Card(swoop)); }
        assert_eq!(c.run.relics[0].counter, 6);
        assert!(c.fault.is_none());
    }
}

#[test]
fn card_order_follows_card_model_compare_to() {
    let mut c = setup(0, RelicId::Anchor);
    let wound = c.new_card(0, CardId::Wound, false).unwrap();
    let upgraded = c.new_card(0, CardId::StrikeIronclad, true).unwrap();
    let sharp = c.new_card(0, CardId::StrikeIronclad, false).unwrap();
    c.cards[sharp as usize].enchantments.push((EnchantmentId::Sharp, 1));
    let plain = c.new_card(0, CardId::StrikeIronclad, false).unwrap();
    let bash = c.new_card(0, CardId::Bash, false).unwrap();
    c.players[0].draw = vec![wound, upgraded, sharp, plain, bash];
    // CardSelectCmd.cs:316-319 `orderby Rarity, card`; CardModel.CompareTo: entry, upgrade
    // level, then a null enchantment before any enchantment.
    assert_eq!(crate::content::draw_selector_order_pub(&c, 0), vec![bash, plain, sharp, upgraded, wound]);
    // StableShuffle sorts first, so the shuffle result is independent of the input order.
    let shuffled = |c: &mut Combat, mut cards: Vec<KRef>| {
        let rng = c.run.rngs.combat_card_selection.clone();
        crate::content::stable_shuffle(c, &mut cards);
        c.run.rngs.combat_card_selection = rng;
        cards
    };
    let a = shuffled(&mut c, vec![wound, upgraded, sharp, plain, bash]);
    let b = shuffled(&mut c, vec![bash, plain, wound, sharp, upgraded]);
    assert_eq!(a, b);
    assert!(c.fault.is_none());
}

#[test]
fn cloning_a_dupe_clones_the_card_it_duplicates() {
    let mut c = setup(0, RelicId::HistoryCourse);
    let original = c.new_card(0, CardId::StrikeIronclad, false).unwrap();
    c.cards[original as usize].keywords |= KW_EXHAUST;
    let iid = c.run.new_card_id();
    let mut dupe = c.cards[original as usize].clone_with_id(iid);
    (dupe.cv.is_dupe, dupe.cv.dupe_of) = (true, Some(original));
    dupe.keywords &= !KW_EXHAUST;
    c.cards.push(dupe);
    let dupe = c.cards.len() as KRef - 1;
    // CardModel.CreateClone (0.113.0): CardScope.CloneCard(DupeOf), so the clone is an
    // ordinary card that keeps the Exhaust the dupe removed.
    let clone = c.create_clone(dupe);
    assert!(!clone.cv.is_dupe && clone.cv.is_clone && clone.has_kw(KW_EXHAUST));
    assert_ne!(clone.instance_id, c.cards[dupe as usize].instance_id);
}

#[test]
fn every_declared_card_tag_has_its_own_bit() {
    // 0.113.0 adds the Fool tags WAH/CHO/KI/SHOOT: nine CardTags no longer fit a u8.
    let mut card = crate::card::Card::from_factory(CardId::StrikeIronclad, false, 1).unwrap();
    for &tag in CardTag::ALL.iter() {
        card.tags = crate::card::tag_bits(&[tag]);
        assert!(CardTag::ALL.iter().all(|&other| card.has_tag(other) == (other == tag)), "{tag:?}");
    }
}

#[test]
fn a_dead_player_selects_nothing_from_its_combat_piles() {
    let mut c = setup(1, RelicId::Anchor);
    let cleanse = c.new_card(1, CardId::Cleanse, false).unwrap();
    let a = c.new_card(1, CardId::StrikeIronclad, false).unwrap();
    let b = c.new_card(1, CardId::Bash, false).unwrap();
    c.players[1].draw = vec![a, b];
    c.cr_mut(1).hp = 0;
    assert!(c.cr(1).is_dead());
    let r = crate::choice::Resolver { src: crate::choice::ChoiceSrc::Card(CardId::Cleanse),
        k: cleanse, target: None, step: 0, arg: 0 };
    // CardSelectCmd.FromCombatPile (0.113.0): the dead chooser gets an empty result.
    c.request_card_choice_for_player(1, &[a, b], PileKind::Draw, r, false);
    assert!(c.pending_choice.is_none());
    assert_eq!(c.players[1].draw, vec![a, b]);
    assert!(c.players[1].exhaust.is_empty() && c.fault.is_none());
}

/// EncounterModel.CalculateGoldProportion (0.113.0 EncounterModel.cs:382): a lone escaped
/// Thieving Hopper leaves 1 - 1/1 of the gold, so RewardsSet adds no GoldReward.
#[test]
fn escaped_thieving_hopper_leaves_no_gold() {
    let mut c = engine_tests::combat();
    c.setup_encounter("THIEVING_HOPPER_WEAK", &mut Rng::new(1));
    assert_eq!(c.gold_proportion(), 1.0);
    let hopper = c.enemies[0];
    c.escape_monster(hopper);
    assert_eq!(c.gold_proportion(), 0.0);
}

/// CombatManager.StartTurn (0.113.0 CombatManager.cs:794-849) runs every seat's
/// SetupPlayerTurn before CheckWinCondition. When a seat's AfterPlayerTurnStart kills the
/// last enemy, later seats still ResetEnergy (hooks yield nothing while IsOverOrEnding, so
/// MaxEnergy is the player's own). Original evidence: targeted/fool
/// mp2-ironclad-fool-a10-seed4600501 row 459.
#[test]
fn later_seats_reset_energy_after_an_earlier_seat_wins_at_turn_start() {
    for owner in 0..3 {
        let mut c = combat();
        let mut r = Relic::new(RelicId::MercuryHourglass); r.owner = owner; c.run.relics.push(r);
        c.setup_encounter("THIEVING_HOPPER_WEAK", &mut Rng::new(1));
        let hopper = c.enemies[0];
        c.creatures[hopper as usize].hp = 1;
        for seat in 0..c.players.len() as CId { c.players[seat].energy = 0; }
        c.start_combat();
        assert!(c.is_over && c.won, "owner {owner}");
        for seat in 0..c.players.len() as CId {
            assert_eq!(c.players[seat].energy, c.players[seat].base_max_energy, "owner {owner} seat {seat}");
        }
    }
}

/// C's Waterfall "Be Nice" (Dingy Dagger), Shrine of the Warlord Weapon/Shield and Byrdine's
/// God Byrd need factories: Models/Cards/{DingyDagger.cs,MightyWeapon.cs,MightyShield.cs,
/// GodByrd.cs} (0.113.0) and My Shinies (ColorlessCardPool).
#[test]
fn new_0113_event_and_colorless_cards_have_factories() {
    for id in [CardId::DingyDagger, CardId::MightyWeapon, CardId::MightyShield,
        CardId::GodByrdCard, CardId::MyShinies] {
        for upgraded in [false, true] {
            assert!(crate::card::Card::from_factory(id, upgraded, 1).is_some(), "{id:?} {upgraded}");
        }
    }
}

/// Original DLL a6cc282c, HumanPlayRecorder evidence
/// `v0.113.0-a6cc282c/full-run-solo/solo-a10-seed1.payload.json`, seq 1 (first combat
/// FUZZY_WURM_CRAWLER_WEAK): Player.PopulateCombatState UnstableShuffles the deck order
/// with Rng.Shuffle (one parent draw), then the opening hand takes the top five.
#[test]
fn first_combat_draw_order_matches_the_original_dll_capture() {
    use CardId::{AscendersBane, Bash, DefendIronclad as D, StrikeIronclad as S};
    let mut c = engine_tests::combat();
    let mut shuffle = Rng::new(0);
    shuffle.inner.s = [3467875479216845641, 11378844343385424140, 4255709515798299456, 17399713576144000694];
    shuffle.counter = 0;
    c.run.rngs.shuffle = shuffle;
    c.run.deck = [S, S, S, S, S, D, D, D, D, Bash, AscendersBane].into_iter().enumerate()
        .map(|(i, id)| crate::card::Card::from_factory(id, false, 100 + i as u32).unwrap()).collect();
    let mut c = Combat::new(c.run, 1);
    c.setup_encounter("FUZZY_WURM_CRAWLER_WEAK", &mut Rng::new(1));
    c.start_combat();
    let ids = |pile: &[KRef]| pile.iter().map(|&k| c.cards[k as usize].id).collect::<Vec<_>>();
    assert_eq!(ids(&c.players[0].hand), vec![D, S, S, S, S]);
    assert_eq!(ids(&c.players[0].draw), vec![Bash, D, S, D, AscendersBane, D]);
    assert_eq!(c.run.rngs.shuffle.counter, 1);
    assert!(c.fault.is_none());
}

/// Same capture, seq 8 -> 9: the round-3 draw empties the draw pile and
/// CardPileCmd.Shuffle StableShuffles the nine discarded cards with Rng.Shuffle.
#[test]
fn reshuffle_order_matches_the_original_dll_capture() {
    use CardId::{Bash, DefendIronclad as D, StrikeIronclad as S};
    let mut c = setup(0, RelicId::Anchor);
    let mut shuffle = Rng::new(0);
    shuffle.inner.s = [6679308512526902515, 10864592954825781509, 9684442313206640649, 3096028559353674317];
    shuffle.counter = 1;
    c.run.rngs.shuffle = shuffle;
    let discard: Vec<KRef> = [D, S, S, S, S, Bash, S, D, D].into_iter()
        .map(|id| c.new_card(0, id, false).unwrap()).collect();
    c.players[0].draw.clear();
    c.players[0].discard = discard;
    c.shuffle_piles(0);
    let ids: Vec<_> = c.players[0].draw.iter().map(|&k| c.cards[k as usize].id).collect();
    assert_eq!(ids, vec![D, D, S, S, D, Bash, S, S, S]);
    assert_eq!(c.run.rngs.shuffle.counter, 2);
    assert!(c.fault.is_none());
}

#[test]
fn uproar_and_catastrophe_sample_card_selection_without_candidates() {
    // Uproar.cs:34-39, Catastrophe.cs:25-30: both StableShuffle calls run on empty lists, and
    // 0.113.0 UnstableShuffle draws its child seed before looking at the list.
    for (id, draws) in [(CardId::Uproar, 2), (CardId::Catastrophe, 4)] {
        let mut c = setup(0, RelicId::Anchor);
        c.start_combat();
        c.players[0].hand.clear(); c.players[0].draw.clear(); c.players[0].discard.clear();
        c.players[0].energy = 3;
        let k = c.new_card(0, id, false).unwrap();
        c.players[0].hand.push(k);
        let before = c.run.rngs.combat_card_selection.counter;
        assert!(c.play_card(0, 0, (id == CardId::Uproar).then_some(0)));
        assert_eq!(c.run.rngs.combat_card_selection.counter - before, draws, "{id:?}");
        assert!(c.fault.is_none(), "{:?}", c.fault);
    }
    // An unplayable attack is the fallback: one empty shuffle, then the fallback shuffle.
    let mut c = setup(0, RelicId::Anchor);
    c.start_combat();
    c.players[0].hand.clear(); c.players[0].draw.clear(); c.players[0].discard.clear();
    c.players[0].energy = 3;
    let strike = c.new_card(0, CardId::StrikeDefect, false).unwrap();
    c.cards[strike as usize].keywords |= KW_UNPLAYABLE;
    c.players[0].draw.push(strike);
    let k = c.new_card(0, CardId::Uproar, false).unwrap();
    c.players[0].hand.push(k);
    let before = c.run.rngs.combat_card_selection.counter;
    assert!(c.play_card(0, 0, Some(0)));
    assert_eq!(c.run.rngs.combat_card_selection.counter - before, 2);
    assert!(c.fault.is_none(), "{:?}", c.fault);
}
