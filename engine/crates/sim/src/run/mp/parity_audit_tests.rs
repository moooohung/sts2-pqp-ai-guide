//! Owner and party behavior from the original 0.113.1 game.
use super::{Character, MpPhase, MpRun, PlayerSpec};
use crate::{action_queue::CombatAction, combat::Combat, rng::Rng, run::{RunManager, RunOptions}, tables::CardId};

const PARTY: [PlayerSpec; 2] = [
    PlayerSpec { net_id: 7, character: Character::Ironclad },
    PlayerSpec { net_id: 42, character: Character::Regent },
];

fn party() -> MpRun { MpRun::new("73001", &PARTY, 0).unwrap() }

fn child(run: &MpRun) -> crate::run::Coord {
    let (x, y) = run.world.run.coord.unwrap();
    let index = run.world.map.point(crate::run::Coord::new(x, y)).unwrap().children[0];
    run.world.map.points[index as usize].coord
}

fn event(id: crate::identity::EventId) -> MpRun {
    let mut run = party();
    run.world.current_room = Some(id.name());
    run.phase = MpPhase::Event;
    run.begin_generic_event(id).unwrap();
    run
}

#[test]
fn audit_mp_tablet_blocks_lethal_decipher_for_that_seat_only() {
    use crate::identity::{EventId, EventOptionId};
    let mut run = event(EventId::TabletOfTruth);
    let p = run.roster.player_mut(1).unwrap();
    p.max_hp = 3;
    p.hp = 3;
    let option = EventOptionId::TabletOfTruthInitialDecipher1;
    assert!(!run.native_event_click_blocked(0, option));
    assert!(run.native_event_click_blocked(1, option));
}

#[test]
fn audit_mp_trial_double_down_cannot_open_the_abandon_popup() {
    use crate::identity::{EventId, EventOptionId};
    let mut run = event(EventId::Trial);
    run.choose_event_option(42, 1, 1).unwrap();
    assert!(run.native_event_options(42, 1).unwrap().unwrap().iter().any(|o| o.native_id() == EventOptionId::TrialRejectDoubleDown));
    assert!(run.native_event_click_blocked(1, EventOptionId::TrialRejectDoubleDown));
}

#[test]
fn audit_mp_reward_proceed_allows_vote_while_peer_picks_cards() {
    let mut run = party();
    run.enter_monster().unwrap();
    run.debug_win_combat().unwrap();
    run.offer_rewards().unwrap();
    run.open_card_reward(42, 1).unwrap();
    run.proceed_rewards(7, 0).unwrap();
    let dest = child(&run);
    run.vote(7, 0, dest).unwrap();
    assert!(run.open_card_screen(1).is_some());
    run.skip_card_screen(42, 1).unwrap();
    run.proceed_rewards(42, 1).unwrap();
    assert_eq!(run.voting.votes()[0].unwrap().coord, dest);
}

#[test]
fn audit_mp_finished_event_seat_can_vote_before_teammate_finishes() {
    let mut run = event(crate::identity::EventId::TabletOfTruth);
    run.choose_event_option(7, 0, 1).unwrap();
    let dest = child(&run);
    run.vote(7, 0, dest).unwrap();
    assert!(!run.native_event_finished(1));
    run.choose_event_option(42, 1, 1).unwrap();
    assert_eq!(run.voting.votes()[0].unwrap().coord, dest);
}

fn give_relic(run: &mut MpRun, seat: usize, id: crate::tables::RelicId) {
    let mut relic = crate::relic::Relic::new(id);
    relic.owner = seat as u8;
    run.roster.player_mut(seat).unwrap().relics.push(relic);
}

#[test]
fn audit_mp_fruit_juice_at_rest_affects_only_its_owner() {
    use crate::tables::PotionId;
    let mut run = party();
    run.enter_rest_site().unwrap();
    run.roster.player_mut(1).unwrap().potions[0] = Some(PotionId::Fruitjuice);
    let before = run.roster.player(1).unwrap().max_hp;
    let other = run.roster.player(0).unwrap().max_hp;
    assert!(run.use_potion(42, 1, 0, Some(0)).is_err());
    run.use_potion(42, 1, 0, None).unwrap();
    assert_eq!(run.roster.player(1).unwrap().max_hp, before + 5);
    assert_eq!(run.roster.player(1).unwrap().potions[0], None);
    assert_eq!(run.roster.player(0).unwrap().max_hp, other);
}

#[test]
fn audit_mp_dream_catcher_with_dingy_rug_offers_rest_reward() {
    use crate::tables::RelicId;
    let mut run = party();
    give_relic(&mut run, 1, RelicId::DreamCatcher);
    give_relic(&mut run, 1, RelicId::DingyRug);
    run.roster.player_mut(1).unwrap().hp = 10;
    run.enter_rest_site().unwrap();
    run.choose_rest_option(42, 1, 0).unwrap();
    let cards = run.rest_card_reward(42, 1).unwrap().unwrap();
    assert_eq!(cards.len(), 3);
    assert!(cards.iter().all(|card| card.owner == 1));
    assert!(run.rest_card_reward(7, 0).unwrap().is_none());
}

#[test]
fn audit_mp_shop_proceed_does_not_wait_for_teammates_mirror() {
    use super::MerchantAction;
    use crate::tables::RelicId;
    let mut run = party();
    run.roster.player_mut(1).unwrap().gold = 500;
    run.enter_merchants().unwrap();
    run.phase = MpPhase::Shop;
    run.shops[1].relics[0].relic_id = RelicId::DollysMirror;
    run.shops[1].relics[0].price = 100;
    assert!(run.merchant_purchase(42, 1, MerchantAction::BuyRelic(0)).unwrap());
    assert!(!run.native_can_leave_shop(42, 1));
    assert!(run.native_can_leave_shop(7, 0));
    run.leave_shop(7, 0).unwrap();
    assert!(run.native_shop_proceeded(0));
    assert!(run.merchant_pickup(42, 1).unwrap().is_some());
}

#[test]
fn audit_mp_room_gold_precedes_gold_appended_by_relic() {
    use crate::{combat::EndReward, tables::RelicId};
    let mut run = party();
    give_relic(&mut run, 1, RelicId::AmethystAubergine);
    run.enter_monster().unwrap();
    run.combat_mut().unwrap().end_rewards.push(EndReward::Gold { owner: 1, amount: 19 });
    run.debug_win_combat().unwrap();
    run.offer_rewards().unwrap();
    assert_eq!(&run.rewards.as_ref().unwrap()[1].gold[1..], &[19, 15]);
}

#[test]
fn audit_mp_prayer_wheel_adds_an_owner_card_reward_after_monster_rooms() {
    // Seed 49459677161146: the owner's extra CardReward draws 9 more Rewards RNG values.
    use crate::tables::RelicId;
    let mut run = party();
    let mut control = party();
    give_relic(&mut run, 1, RelicId::PrayerWheel);
    for run in [&mut run, &mut control] {
        run.enter_monster().unwrap();
        run.debug_win_combat().unwrap();
        run.offer_rewards().unwrap();
    }
    let rewards = &run.rewards.as_ref().unwrap()[1];
    assert_eq!(rewards.extra_cards.len(), 1);
    assert_eq!(rewards.extra_cards[0].as_ref().unwrap().len(), 3);
    assert!(run.rewards.as_ref().unwrap()[0].extra_cards.is_empty());
    let counter = |r: &MpRun, seat| r.roster.player(seat).unwrap().rngs.rewards.counter;
    assert_eq!(counter(&run, 0), counter(&control, 0));
    assert!(counter(&run, 1) > counter(&control, 1));
}

#[test]
fn audit_mp_paels_growth_clones_only_the_resting_owners_card() {
    let mut run = party();
    run.phase = MpPhase::Map;
    run.obtain_paels_growth(42, 1).unwrap();
    let id = run.paels_growth_choices[1].as_ref().unwrap()[0];
    run.select_paels_growth_card(42, 1, id).unwrap();
    let before = run.roster.player(1).unwrap().deck.len();
    let other = run.roster.player(0).unwrap().deck.len();
    run.enter_rest_site().unwrap();
    let index = run.rest_options(42, 1).unwrap().iter().position(|&(s, enabled)| s == "CLONE" && enabled).unwrap();
    run.choose_rest_option(42, 1, index).unwrap();
    let deck = &run.roster.player(1).unwrap().deck;
    assert_eq!(deck.len(), before + 1);
    assert_ne!(deck.last().unwrap().instance_id, id);
    assert_eq!(run.roster.player(0).unwrap().deck.len(), other);
    assert!(run.native_rest_proceed_available(1));
}

#[test]
fn audit_mp_final_act_boss_preserves_the_hunts_owner_reward() {
    use crate::{combat::EndReward, tables::RoomType};
    let mut run = MpRun::new_debug_late_boss("73001", &PARTY, 10, 2).unwrap();
    run.combat_mut().unwrap().end_rewards.push(EndReward::Card { owner: 1, room: RoomType::Boss });
    run.debug_win_combat().unwrap();
    run.offer_rewards().unwrap();
    let rewards = run.rewards.as_ref().unwrap();
    assert!(rewards[0].extra_cards.is_empty());
    assert!(rewards.iter().all(|r| r.cards.is_empty()));
    assert_eq!(rewards[1].extra_cards.first().and_then(Option::as_ref).map(Vec::len), Some(3));
}

#[test]
fn audit_mp_lethal_shears_outside_combat_leave_owner_at_one() {
    use crate::tables::PotionId;
    let mut run = party();
    run.phase = MpPhase::Map;
    let owner = run.roster.player_mut(1).unwrap();
    owner.hp = 10;
    owner.potions[0] = Some(PotionId::Fairyinabottle);
    run.obtain_precarious_shears(42, 1).unwrap();
    let choices = run.shears_choices[1].as_ref().unwrap();
    let selected = [choices[0], choices[1]];
    run.select_precarious_shears_cards(42, 1, &selected).unwrap();
    let owner = run.roster.player(1).unwrap();
    assert!(owner.deck.iter().all(|card| !selected.contains(&card.instance_id)));
    assert_eq!((owner.hp, owner.potions[0]), (1, Some(PotionId::Fairyinabottle)));
}

fn fight() -> Combat {
    let mut ctx = RunManager::new(17, RunOptions::default()).run_ctx().clone();
    ctx.deck.clear();
    ctx.relics.clear();
    ctx.all_cards_unlocked = Some(true);
    let mut c = Combat::new(ctx, 19);
    c.add_player(80, 80, 3, 0, &[]);
    c.players[0].character = Some(Character::Ironclad);
    c.players[1].character = Some(Character::Regent);
    c.setup_encounter("SLUDGE_SPINNER_WEAK", &mut Rng::new(23));
    c.start_combat();
    c
}

#[test]
fn audit_mp_midturn_death_releases_the_first_readiness_barrier() {
    let mut c = fight();
    c.enqueue_player_action(0, CombatAction::EndTurn).unwrap();
    c.kill_creature(1);
    assert!(c.cr(1).is_dead() && !c.is_over);
    assert!(c.needs_enemy_turn_acknowledgement(0));
}

#[test]
fn audit_mp_selector_does_not_undo_irrevocable_ready() {
    use crate::tables::PotionId;
    let mut c = fight();
    c.enqueue_player_action(1, CombatAction::EndTurn).unwrap();
    c.players_cannot_unend_turn |= 1 << 1;
    c.run.potions = vec![Some(PotionId::Attackpotion)];
    c.enqueue_player_action(0, CombatAction::UsePotion { slot: 0, target: Some(1) }).unwrap();
    assert!(c.pending_choice_for_player(1).is_some());
    assert!(c.is_player_ready_to_end_turn(1), "the choice is allowed, undoing the forced end is not");
}

#[test]
fn audit_mp_void_form_ends_only_the_caster_turn() {
    let mut c = fight();
    let card = c.new_card(1, CardId::VoidForm, false).unwrap();
    c.players[1].hand.push(card);
    c.enqueue_player_action(1, CombatAction::PlayCard { card, target: None }).unwrap();
    assert_eq!(c.round, 1, "the teammate has not ended turn");
    assert!(c.is_player_ready_to_end_turn(1));
    assert!(!c.can_unend_player_turn(1));
    assert!(!c.is_player_ready_to_end_turn(0));
}

#[test]
fn audit_mp_tutor_target_chooses_from_own_draw_pile() {
    let mut c = fight();
    for id in [CardId::StrikeIronclad, CardId::DefendIronclad] {
        let card = c.new_card(0, id, false).unwrap();
        c.players[0].draw.push(card);
    }
    let tutor = c.new_card(1, CardId::Tutor, false).unwrap();
    c.players[1].hand.push(tutor);
    c.enqueue_player_action(1, CombatAction::PlayCard { card: tutor, target: Some(0) }).unwrap();
    assert!(c.pending_choice_for_player(1).is_none(), "the caster does not choose");
    assert!(c.pending_choice_for_player(0).is_some(), "Tutor.cs passes the target player to FromCombatPile");
    // BranchingPlayerChoiceContext: the caster's play finishes while the ally chooses.
    assert!(c.players[1].discard.contains(&tutor) && c.players[1].play.is_empty());
    assert!(c.resolve_pending_choice_for_player(0, Some(0)));
    assert!(c.fault.is_none(), "{:?}", c.fault);
    assert_eq!((c.players[0].hand.len(), c.players[0].draw.len()), (1, 1));
}

#[test]
fn audit_mp_largesse_counts_for_casters_supermassive() {
    let mut c = fight();
    let gift = c.new_card(1, CardId::Largesse, false).unwrap();
    c.players[1].hand.push(gift);
    c.enqueue_player_action(1, CombatAction::PlayCard { card: gift, target: Some(0) }).unwrap();
    assert_eq!(c.players[0].hand.len(), 1, "the ally received the gift");
    let enemy = c.enemies[0];
    let before = c.cr(enemy).hp;
    let attack = c.new_card(1, CardId::Supermassive, false).unwrap();
    c.players[1].hand.push(attack);
    c.enqueue_player_action(1, CombatAction::PlayCard { card: attack, target: Some(enemy) }).unwrap();
    assert_eq!(before - c.cr(enemy).hp, 8, "5 base + 3 for the caster's creation");
}
