//! MP NRewardsScreen buttons and the screens they open, as NativeObs candidates: every reward
//! is its own button and a CardReward's button opens its NCardRewardSelectionScreen
//! (CardReward.OnSelect, CardReward.cs:155-164) whose cards and alternatives are the only
//! clickable buttons until it closes. Also the rest site's Cook deck selection.
use sts2_native_obs::*;
use sts2_sim::card::Card;
use sts2_sim::run::mp::{Character, MpPhase, MpRun, PlayerRewards, PlayerSpec};
use sts2_sim::tables::CardId;

const NET: u64 = 10;

fn decision() -> DecisionId { DecisionId { episode: 7, generation: 0, actor: 0 } }

fn cards(ids: &[CardId], first: u32) -> Vec<Card> {
    ids.iter().enumerate().map(|(i, &id)| Card::from_factory(id, false, first + i as u32).unwrap()).collect()
}

/// Seat 0 at the rewards screen with `rewards`; seat 1 has an empty, completed set.
fn at_rewards(rewards: PlayerRewards) -> MpRun {
    let mut run = MpRun::new("MP-REWARD-SCREENS", &[
        PlayerSpec { net_id: NET, character: Character::Ironclad },
        PlayerSpec { net_id: 11, character: Character::Silent },
    ], 10).unwrap();
    run.phase = MpPhase::Rewards;
    run.rewards = Some(vec![rewards, PlayerRewards { completed: true, ..PlayerRewards::default() }]);
    run
}

/// The sampleable candidates' commands, potion belt excluded.
fn commands(run: &MpRun, encoder: &mut NativeEncoder, obs: &mut NativeObsV1, decision: DecisionId) -> Vec<(usize, Command)> {
    encoder.encode_multiplayer(run, decision, NET, obs).unwrap();
    let view = obs.view().unwrap();
    (0..view.candidate_len).filter(|&i| view.candidates.sampleable(i, view.candidate_len))
        .map(|i| (i, obs.binding(i, decision, NET).unwrap().command))
        .filter(|(_, c)| !matches!(c, Command::MpUsePotion { .. } | Command::MpDiscardPotion { .. })).collect()
}

fn click(run: &mut MpRun, encoder: &mut NativeEncoder, decision: &mut DecisionId, command: Command) {
    let mut obs = NativeObsV1::new();
    let offered = commands(run, encoder, &mut obs, *decision);
    let index = offered.iter().find(|(_, c)| *c == command).unwrap_or_else(|| panic!("{command:?} not offered: {offered:?}")).0;
    encoder.dispatch_multiplayer(run, decision, NET, &mut obs, index).unwrap();
}

fn offered(run: &MpRun, encoder: &mut NativeEncoder, decision: DecisionId) -> Vec<Command> {
    commands(run, encoder, &mut NativeObsV1::new(), decision).into_iter().map(|(_, c)| c).collect()
}

/// RewardsSet.WithRewardsFromRoom appends CombatRoom.ExtraRewards: an extra CardReward is its
/// own NRewardButton opening its own card screen, not a direct card pick.
#[test]
fn an_extra_card_reward_opens_its_own_card_screen() {
    let mut run = at_rewards(PlayerRewards {
        cards: cards(&[CardId::Anger, CardId::Thunderclap, CardId::Armaments], 900),
        extra_cards: vec![Some(cards(&[CardId::Bash, CardId::Headbutt], 910))],
        ..PlayerRewards::default()
    });
    let (mut encoder, mut decision) = (NativeEncoder::new(), decision());
    assert_eq!(offered(&run, &mut encoder, decision), [Command::MpOpenCardReward,
        Command::MpOpenExtraCardReward { index: 0 }, Command::MpProceedRewards]);
    click(&mut run, &mut encoder, &mut decision, Command::MpOpenExtraCardReward { index: 0 });
    assert_eq!(offered(&run, &mut encoder, decision), [Command::MpTakeCard { index: 0 },
        Command::MpTakeCard { index: 1 }, Command::MpSkipCardScreen]);
    click(&mut run, &mut encoder, &mut decision, Command::MpTakeCard { index: 1 });
    assert_eq!(run.roster.player(0).unwrap().deck.last().unwrap().id, CardId::Headbutt);
    assert_eq!(offered(&run, &mut encoder, decision), [Command::MpOpenCardReward, Command::MpProceedRewards]);
}

/// Driftwood's CanReroll: REROLL is a card screen alternative, offered once; the screen stays
/// open on the new offer.
#[test]
fn driftwood_reroll_is_a_card_screen_alternative_offered_once() {
    let mut run = at_rewards(PlayerRewards {
        cards: cards(&[CardId::Anger, CardId::Thunderclap, CardId::Armaments], 900),
        card_reroll: Some(sts2_sim::tables::RoomType::Elite),
        ..PlayerRewards::default()
    });
    let (mut encoder, mut decision) = (NativeEncoder::new(), decision());
    assert_eq!(offered(&run, &mut encoder, decision), [Command::MpOpenCardReward, Command::MpProceedRewards]);
    click(&mut run, &mut encoder, &mut decision, Command::MpOpenCardReward);
    let screen = [Command::MpTakeCard { index: 0 }, Command::MpTakeCard { index: 1 }, Command::MpTakeCard { index: 2 },
        Command::MpSkipCardScreen];
    assert_eq!(offered(&run, &mut encoder, decision), [&screen[..], &[Command::MpRerollCardReward]].concat());
    let before = run.rewards.as_ref().unwrap()[0].cards.clone();
    click(&mut run, &mut encoder, &mut decision, Command::MpRerollCardReward);
    assert_ne!(run.rewards.as_ref().unwrap()[0].cards.iter().map(|c| c.instance_id).collect::<Vec<_>>(),
        before.iter().map(|c| c.instance_id).collect::<Vec<_>>());
    assert_eq!(offered(&run, &mut encoder, decision), screen);
}

/// Pael's Wing: SACRIFICE is a card screen alternative that completes the CardReward.
#[test]
fn paels_wing_sacrifice_is_a_card_screen_alternative() {
    let mut run = at_rewards(PlayerRewards {
        cards: cards(&[CardId::Anger, CardId::Thunderclap, CardId::Armaments], 900),
        ..PlayerRewards::default()
    });
    let mut wing = sts2_sim::relic::Relic::new(sts2_sim::tables::RelicId::PaelsWing); wing.owner = 0;
    run.roster.player_mut(0).unwrap().relics.push(wing);
    let relic = run.roster.player(0).unwrap().relics.len() as u32 - 1;
    let (mut encoder, mut decision) = (NativeEncoder::new(), decision());
    assert_eq!(offered(&run, &mut encoder, decision), [Command::MpOpenCardReward, Command::MpProceedRewards]);
    click(&mut run, &mut encoder, &mut decision, Command::MpOpenCardReward);
    assert_eq!(offered(&run, &mut encoder, decision), [Command::MpTakeCard { index: 0 }, Command::MpTakeCard { index: 1 },
        Command::MpTakeCard { index: 2 }, Command::MpSkipCardScreen, Command::MpSacrificeCardReward { relic }]);
    let deck = run.roster.player(0).unwrap().deck.len();
    click(&mut run, &mut encoder, &mut decision, Command::MpSacrificeCardReward { relic });
    assert!(run.rewards.as_ref().unwrap()[0].card_taken);
    let p = run.roster.player(0).unwrap();
    assert_eq!((p.deck.len(), p.relics[relic as usize].counter), (deck, 1));
    assert_eq!(offered(&run, &mut encoder, decision), [Command::MpProceedRewards]);
}

/// Meat Cleaver's Cook (CookRestSiteOption.OnSelect, CookRestSiteOption.cs:43-59): an
/// NDeckCardSelectScreen of exactly two removable cards. The grid offers the cards and Close;
/// the second card opens the preview, whose confirm cooks and whose cancel clears the selection
/// back to the grid (NDeckCardSelectScreen.cs:170-265).
#[test]
fn cook_is_a_two_card_deck_selection_with_a_confirm_preview() {
    let mut run = at_rewards(PlayerRewards::default());
    let mut cleaver = sts2_sim::relic::Relic::new(sts2_sim::tables::RelicId::MeatCleaver); cleaver.owner = 0;
    run.roster.player_mut(0).unwrap().relics.push(cleaver);
    // Both seats travel to a rest site.
    run.rewards = None; run.phase = MpPhase::Map;
    let (x, y) = run.world.run.coord.unwrap();
    let child = run.world.map.point(sts2_sim::run::Coord::new(x, y)).unwrap().children[0] as usize;
    run.world.map.points[child].point_type = sts2_sim::tables::MapPointType::RestSite;
    let coord = run.world.map.points[child].coord;
    for seat in 0..2 { run.vote(NET + seat as u64, seat, coord).unwrap(); }
    assert_eq!(run.phase, MpPhase::RestSite);
    let cook = run.native_rest_options(0).unwrap().iter().position(|&(kind, _)| kind == sts2_sim::run::RestOptionKind::Cook).unwrap();
    let (mut encoder, mut decision) = (NativeEncoder::new(), decision());
    let removable: Vec<u32> = run.roster.player(0).unwrap().deck.iter()
        .filter(|c| c.id != CardId::AscendersBane).map(|c| c.instance_id).collect();
    let grid = |screen: &[Command]| {
        let toggles = screen.iter().filter(|c| matches!(c, Command::ToggleSelection { .. })).count();
        let close = screen.iter().filter(|c| matches!(c, Command::MpRestCookCards { selection } if selection.len == 0)).count();
        toggles == removable.len() && close == 1 && screen.len() == toggles + 1
    };
    let preview = |screen: &[Command]| screen.len() == 2 && screen[1] == Command::CancelSelectionPreview
        && matches!(screen[0], Command::MpRestCookCards { selection } if selection.len == 2);
    let before = format!("{:?}", run.roster.player(0).unwrap());
    click(&mut run, &mut encoder, &mut decision, Command::MpRestOption { index: cook as u32 });
    let screen = offered(&run, &mut encoder, decision);
    assert!(grid(&screen), "the grid: one toggle per removable card and Close: {screen:?}");
    // Close: FromDeckForRemoval returns no cards, OnSelect fails and Cook stays.
    click(&mut run, &mut encoder, &mut decision, screen[removable.len()]);
    assert_eq!(format!("{:?}", run.roster.player(0).unwrap()), before);
    click(&mut run, &mut encoder, &mut decision, Command::MpRestOption { index: cook as u32 });
    click(&mut run, &mut encoder, &mut decision, Command::ToggleSelection { index: 0 });
    assert!(grid(&offered(&run, &mut encoder, decision)), "one card keeps the grid and its Close");
    click(&mut run, &mut encoder, &mut decision, Command::ToggleSelection { index: 1 });
    assert!(preview(&offered(&run, &mut encoder, decision)), "the second card opens the preview");
    click(&mut run, &mut encoder, &mut decision, Command::CancelSelectionPreview);
    assert!(grid(&offered(&run, &mut encoder, decision)), "preview cancel returns to the grid");
    assert_eq!(format!("{:?}", run.roster.player(0).unwrap()), before);
    click(&mut run, &mut encoder, &mut decision, Command::ToggleSelection { index: 2 });
    click(&mut run, &mut encoder, &mut decision, Command::ToggleSelection { index: 3 });
    let screen = offered(&run, &mut encoder, decision);
    assert!(preview(&screen), "{screen:?}");
    let max_hp = run.roster.player(0).unwrap().max_hp;
    click(&mut run, &mut encoder, &mut decision, screen[0]);
    let p = run.roster.player(0).unwrap();
    assert_eq!(p.max_hp, max_hp + 5);
    let deck: Vec<u32> = p.deck.iter().map(|c| c.instance_id).collect();
    assert!(!deck.contains(&removable[2]) && !deck.contains(&removable[3]));
    assert!(deck.contains(&removable[0]) && deck.contains(&removable[1]));
}

/// ForbiddenGrimoirePower's CardRemovalReward: its button opens DoUnsyncedCardRemoval's deck
/// selection of one card (Cancelable): selecting a card opens the preview, whose cancel keeps
/// the card and the reward and returns to the grid, and whose confirm removes the card; Close
/// keeps the reward (NDeckCardSelectScreen.cs:170-265).
#[test]
fn a_card_removal_reward_opens_a_cancelable_deck_removal_screen() {
    let mut run = at_rewards(PlayerRewards { card_removals: vec![false], ..PlayerRewards::default() });
    // FromDeckForRemoval offers removable cards: the A10 Ascender's Bane is not (IsRemovable).
    let deck: Vec<u32> = run.roster.player(0).unwrap().deck.iter()
        .filter(|c| c.id != CardId::AscendersBane).map(|c| c.instance_id).collect();
    assert_eq!(deck.len() + 1, run.roster.player(0).unwrap().deck.len());
    let (mut encoder, mut decision) = (NativeEncoder::new(), decision());
    assert_eq!(offered(&run, &mut encoder, decision), [Command::MpOpenCardRemoval { index: 0 }, Command::MpProceedRewards]);
    click(&mut run, &mut encoder, &mut decision, Command::MpOpenCardRemoval { index: 0 });
    let mut grid: Vec<Command> = (0..deck.len() as u32).map(|index| Command::ToggleSelection { index }).collect();
    grid.push(Command::MpCancelCardRemoval);
    assert_eq!(offered(&run, &mut encoder, decision), grid);
    click(&mut run, &mut encoder, &mut decision, Command::MpCancelCardRemoval);
    assert_eq!(offered(&run, &mut encoder, decision), [Command::MpOpenCardRemoval { index: 0 }, Command::MpProceedRewards]);
    click(&mut run, &mut encoder, &mut decision, Command::MpOpenCardRemoval { index: 0 });
    click(&mut run, &mut encoder, &mut decision, Command::ToggleSelection { index: 2 });
    let preview = |instance| vec![Command::MpTakeCardRemoval { instance }, Command::CancelSelectionPreview];
    assert_eq!(offered(&run, &mut encoder, decision), preview(deck[2]));
    click(&mut run, &mut encoder, &mut decision, Command::CancelSelectionPreview);
    assert_eq!(offered(&run, &mut encoder, decision), grid, "preview cancel returns to the grid");
    assert_eq!(run.roster.player(0).unwrap().deck.len(), deck.len() + 1);
    assert_eq!(run.rewards.as_ref().unwrap()[0].card_removals, [false]);
    click(&mut run, &mut encoder, &mut decision, Command::ToggleSelection { index: 3 });
    assert_eq!(offered(&run, &mut encoder, decision), preview(deck[3]));
    click(&mut run, &mut encoder, &mut decision, Command::MpTakeCardRemoval { instance: deck[3] });
    let after: Vec<u32> = run.roster.player(0).unwrap().deck.iter()
        .filter(|c| c.id != CardId::AscendersBane).map(|c| c.instance_id).collect();
    assert_eq!(after, [&deck[..3], &deck[4..]].concat());
    assert_eq!(offered(&run, &mut encoder, decision), [Command::MpProceedRewards]);
}

/// NRestSiteRoom's proceed opens that player's map with travel enabled (ShowProceedButton,
/// OnProceedButtonReleased, NRestSiteRoom.cs:458-469): the seat votes while its teammate still
/// chooses; the room exits once every rest site completed (RestSiteRoom.cs:45).
#[test]
fn a_proceeded_rest_seat_is_offered_its_map_votes() {
    let mut run = at_rewards(PlayerRewards::default());
    run.rewards = None; run.phase = MpPhase::Map;
    let (x, y) = run.world.run.coord.unwrap();
    let child = run.world.map.point(sts2_sim::run::Coord::new(x, y)).unwrap().children[0] as usize;
    run.world.map.points[child].point_type = sts2_sim::tables::MapPointType::RestSite;
    let coord = run.world.map.points[child].coord;
    for seat in 0..2 { run.vote(NET + seat as u64, seat, coord).unwrap(); }
    assert_eq!(run.phase, MpPhase::RestSite);
    let (mut encoder, mut decision) = (NativeEncoder::new(), decision());
    click(&mut run, &mut encoder, &mut decision, Command::MpRestOption { index: 0 });
    click(&mut run, &mut encoder, &mut decision, Command::MpSkipRest);
    let votes: Vec<Command> = run.world.map.point(coord).unwrap().children.iter()
        .map(|&i| run.world.map.points[i as usize].coord).map(|c| Command::MpMove { x: c.col, y: c.row }).collect();
    assert!(!votes.is_empty());
    assert_eq!(offered(&run, &mut encoder, decision), votes);
    click(&mut run, &mut encoder, &mut decision, votes[0]);
    assert_eq!(run.phase, MpPhase::RestSite, "the room exits once the teammate proceeds");
    assert!(run.voting.votes()[0].is_some());
}
