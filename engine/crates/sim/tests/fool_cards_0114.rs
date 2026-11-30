//! 0.114.0 Fool card reworks (decompiled-0.114.0-ddceb879 Models/Cards), played by seat 1.
use sts2_sim::{
    card::CId,
    combat::{Combat, PileKind, PilePos},
    run::RunManager,
    tables::{CardId, MonsterKind, PowerId},
};

fn fight() -> (Combat, CId) {
    let mut c = Combat::new(RunManager::new(7, Default::default()).run_ctx().clone(), 1);
    c.add_player(80, 80, 3, 0, &[]);
    let (enemy, ai) = c.create_monster(MonsterKind::SludgeSpinner, 0);
    let enemy = c.add_enemy(enemy, ai);
    c.combat_started = true;
    c.cr_mut(enemy).hp = 100;
    c.cr_mut(enemy).max_hp = 100;
    (c, enemy)
}

fn play(c: &mut Combat, id: CardId, upgraded: bool, target: Option<CId>) -> u32 {
    let k = c.new_card(1, id, upgraded).unwrap();
    c.execute_card_play(k, target, false, false);
    k as u32
}

fn hand_ids(c: &Combat) -> Vec<CardId> {
    c.players[1].hand.iter().map(|&k| c.cards[k as usize].id).collect()
}

#[test]
fn arrow_stab_hits_then_applies_aim_without_a_discard_pick() {
    let (mut c, enemy) = fight();
    c.gain_arrow_slot(1);
    let strike = c.new_card(1, CardId::FoolishShot, false).unwrap();
    c.players[1].discard.push(strike);
    play(&mut c, CardId::ArrowStab, false, Some(enemy));
    assert_eq!(c.fault, None);
    assert!(c.pending_choice.is_none());
    assert_eq!(c.cr(enemy).hp, 87);
    assert_eq!(c.power_amount(1, PowerId::Aim), 6);
}

/// CardPile.AddInternal: a Shoot card entering an arrowless non-Fool owner's combat pile gives
/// that owner one arrow slot (Blot Out the Sky's Sky Shot in the 0.114.0 fool_nonowner capture).
#[test]
fn shoot_card_gives_an_arrowless_owner_one_slot() {
    let (mut c, enemy) = fight();
    assert_eq!(c.players[1].fool.arrows.arrows.len(), 0);
    let sky = c.new_card(1, CardId::SkyShot, false).unwrap();
    c.add_generated_card(sky, PileKind::Hand, PilePos::Bottom, true);
    let quick = c.new_card(1, CardId::QuickShot, false).unwrap();
    c.add_generated_card(quick, PileKind::Hand, PilePos::Bottom, true);
    assert_eq!(c.players[1].fool.arrows.arrows.len(), 1);
    c.execute_card_play(sky, Some(enemy), false, false);
    assert_eq!(c.fault, None);
    assert_eq!(c.cr(enemy).hp, 70);
    assert_eq!(c.power_amount(enemy, PowerId::Impaled), 1);
}

#[test]
fn heavy_shot_triples_aim() {
    let (mut c, enemy) = fight();
    c.gain_arrow_slot(1);
    c.apply_power_to(1, PowerId::Aim, 2, Some(1)).unwrap();
    play(&mut c, CardId::HeavyShot, false, Some(enemy));
    assert_eq!(c.fault, None);
    assert_eq!(c.cr(enemy).hp, 100 - (16 + 2 * 3));
}

#[test]
fn upgraded_punch_of_joy_transforms_two_sadness() {
    let (mut c, enemy) = fight();
    for _ in 0..3 {
        let sadness = c.new_card(1, CardId::Sadness, false).unwrap();
        c.players[1].hand.push(sadness);
    }
    play(&mut c, CardId::PunchOfJoy, true, Some(enemy));
    assert_eq!(c.fault, None);
    assert_eq!(c.cr(enemy).hp, 84);
    let hand = hand_ids(&c);
    assert_eq!(hand.iter().filter(|&&id| id == CardId::Joy).count(), 2);
    assert_eq!(hand.iter().filter(|&&id| id == CardId::Sadness).count(), 1);
}

#[test]
fn vitriol_adds_two_sadness() {
    let (mut c, enemy) = fight();
    play(&mut c, CardId::Vitriol, false, Some(enemy));
    assert_eq!(c.fault, None);
    assert_eq!(c.power_amount(enemy, PowerId::Weak), 2);
    assert_eq!(hand_ids(&c), [CardId::Sadness, CardId::Sadness]);
}

#[test]
fn trick_shot_draws_after_shooting_and_is_discarded() {
    let (mut c, enemy) = fight();
    c.gain_arrow_slot(1);
    for _ in 0..3 {
        let card = c.new_card(1, CardId::StrikeFool, false).unwrap();
        c.players[1].draw.push(card);
    }
    let trick = play(&mut c, CardId::TrickShot, false, Some(enemy));
    assert_eq!(c.fault, None);
    assert_eq!(c.cr(enemy).hp, 88);
    assert_eq!(c.players[1].hand.len(), 2);
    assert!(c.players[1].discard.iter().any(|&k| k as u32 == trick));
}

#[test]
fn wah_ki_puts_a_discarded_card_on_top_of_the_draw_pile() {
    let (mut c, enemy) = fight();
    let discarded = c.new_card(1, CardId::StrikeFool, false).unwrap();
    c.players[1].discard.push(discarded);
    play(&mut c, CardId::WahKi, false, Some(enemy));
    if c.pending_choice.is_some() {
        assert!(c.resolve_pending_choice(Some(0)));
    }
    assert_eq!(c.fault, None);
    assert_eq!(c.cr(enemy).hp, 94);
    assert_eq!(c.players[1].draw.last(), Some(&discarded));
    assert_eq!(c.power_amount(1, PowerId::EnergyNextTurn), 0);
}

#[test]
fn wah_cho_ki_blocks_after_its_attack() {
    let (mut c, enemy) = fight();
    c.apply_power_to(enemy, PowerId::Thorns, 3, Some(enemy)).unwrap();
    let hp = c.cr(1).hp;
    play(&mut c, CardId::WahChoKi, false, Some(enemy));
    assert_eq!(c.fault, None);
    assert_eq!(c.cr(enemy).hp, 92);
    assert_eq!(c.cr(1).hp, hp - 3, "Thorns lands before the Block");
    assert_eq!(c.cr(1).block, 8);
}

#[test]
fn recall_retrieves_arrows_without_a_discard_pick_and_exhausts() {
    let (mut c, enemy) = fight();
    c.gain_arrow_slot(1);
    let available = c.available_arrows(1);
    play(&mut c, CardId::FoolishShot, false, Some(enemy));
    assert_eq!(c.available_arrows(1), available - 1);
    let recall = play(&mut c, CardId::Recall, false, Some(enemy));
    assert_eq!(c.fault, None);
    assert!(c.pending_choice.is_none());
    assert_eq!(c.available_arrows(1), available);
    assert!(c.players[1].exhaust.iter().any(|&k| k as u32 == recall));
}

#[test]
fn wah_symphony_counts_only_cho_and_ki_cards() {
    let (mut c, enemy) = fight();
    for id in [CardId::WahSweep, CardId::ChoFirm] {
        let card = c.new_card(1, id, false).unwrap();
        c.players[1].hand.push(card);
    }
    play(&mut c, CardId::WahSymphony, false, None);
    assert_eq!(c.fault, None);
    assert_eq!(c.cr(enemy).hp, 100 - (6 + 4));
}
