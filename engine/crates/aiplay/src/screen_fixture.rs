//! Compares the advisor's live projection of a screen the original game staged with the native encoder's observation
//! of the same state (`shop_fixture::compare`). The native side is staged from the game's own facts
//! (`screen-spec.json`), never from the live snapshot; a click that opens the screen on the game's side (the event
//! choice already made, the removal begun, Mend chosen) is dispatched through the encoder, as play reaches it.
use super::*;
use super::shop_fixture::{Encoded, card, deck, relic, run_fixture, seat_fixture, shop_fixture};
use sts2_sim::run::{RewardFixture, RunFixture, SeatFixture, mp::{MpRun, PlayerSpec}};

fn character(name: &str) -> Result<Character, String> {
    Character::from_name(name).ok_or_else(|| format!("unknown character {name}"))
}
fn index(value: &Value) -> Result<usize, String> {
    value.as_u64().and_then(|n| usize::try_from(n).ok()).ok_or_else(|| format!("index {value}"))
}
fn rewards(screen: &Value) -> Result<Vec<RewardFixture>, String> {
    screen["rewards"].as_array().ok_or("rewards")?.iter().map(|reward| Ok(match reward["kind"].as_str() {
        Some("gold") => RewardFixture::Gold(reward["amount"].as_i64().and_then(|n| i32::try_from(n).ok()).ok_or("gold amount")?),
        Some("special_card") => RewardFixture::SpecialCard(card(reward["card"]["id"].as_str().ok_or("special card")?)?,
            reward["card"]["upgrades"].as_i64().unwrap_or(0) > 0),
        Some("card") => RewardFixture::Cards(deck(&reward["cards"])?),
        Some("card_removal") => RewardFixture::CardRemoval,
        kind => return Err(format!("reward kind {kind:?}")),
    })).collect()
}
fn relics(names: &Value) -> Result<Vec<sts2_sim::tables::RelicId>, String> {
    names.as_array().ok_or("relics")?.iter().map(|name| relic(name.as_str().ok_or("relic")?)).collect()
}

/// The sampleable candidate whose command `wanted` accepts.
fn slot(obs: &NativeObsV1, decision: DecisionId, net_id: u64, wanted: impl Fn(&Binding) -> bool) -> Result<usize, String> {
    let view = obs.view().map_err(|e| format!("{e:?}"))?;
    (0..view.candidate_len).find(|&i| view.candidates.sampleable(i, view.candidate_len)
        && obs.binding(i, decision, net_id).is_ok_and(|binding| wanted(&binding)))
        .ok_or_else(|| "the staged screen does not offer the game's click".to_string())
}

/// The native observation of the staged screen and, for an event, the state the game's choices led to.
pub struct Staged { pub native: Box<NativeObsV1>, pub seat: Option<SeatFixture> }

fn solo(spec: &Value, run: RunFixture, relational: bool) -> Result<Staged, String> {
    let seed: u64 = spec["numeric_seed"].as_str().ok_or("numeric_seed")?.parse().map_err(|_| "numeric_seed")?;
    let player = &spec["players"][0];
    let options = RunOptions { ascension: spec["ascension"].as_i64().ok_or("ascension")? as i32, ..RunOptions::default() };
    let mut game = RunManager::from_numeric_seed(seed, options, character(player["character"].as_str().ok_or("character")?)?);
    let screen = &spec["screen"];
    let mut encoder = sts2_policy::native::encoder_for_policy(relational);
    let mut decision = DecisionId { episode: 0, generation: 0, actor: 0 };
    let mut native = Box::new(NativeObsV1::new());
    let mut seat = None;
    match screen["kind"].as_str() {
        Some("rewards") => game.stage_rewards_fixture(&run, &rewards(screen)?,
            if screen["open"].is_null() { None } else { Some(index(&screen["open"])?) })?,
        Some("treasure") => game.stage_treasure_fixture(&run, relics(&screen["relics"])?.first().copied().ok_or("chest relic")?)?,
        Some("event") => {
            // The event begins with the seat as it was before the game's choices.
            let mut before = run.clone();
            before.seats[0] = seat_fixture(&screen["seat_before"])?;
            let event = sts2_sim::identity::EventId::from_name(screen["event"].as_str().ok_or("event")?)
                .ok_or("unknown event")?;
            game.stage_event_fixture(&before, event)?;
            for choice in screen["choices"].as_array().ok_or("choices")? {
                let choice = index(choice)? as u64;
                encoder.encode_solo(&game, decision, &mut native).map_err(|e| format!("{e:?}"))?;
                let at = slot(&native, decision, 1, |binding| binding.offer_instance == Some(choice)
                    && matches!(binding.command, Command::Solo(SoloCommand::EventChoice { .. })))?;
                encoder.dispatch_solo(&mut game, &mut decision, &mut native, at).map_err(|e| format!("{e:?}"))?;
            }
            seat = Some(seat_after(&game));
        }
        Some("combat") => {
            // The combat begins with the seat as it was before its potions were used.
            let mut before = run.clone();
            before.seats[0] = seat_fixture(&screen["seat_before"])?;
            let name = screen["encounter"].as_str().ok_or("encounter")?;
            let encounter = sts2_sim::identity::EncounterId::from_name(name).ok_or_else(|| format!("unknown encounter {name}"))?;
            game.stage_combat_fixture(&before, encounter, sts2_sim::tables::RoomType::Monster)?;
            for used in screen["potions_used"].as_array().ok_or("potions_used")? {
                let used = index(used)? as u32;
                encoder.encode_solo(&game, decision, &mut native).map_err(|e| format!("{e:?}"))?;
                let at = slot(&native, decision, 1, |binding|
                    matches!(binding.command, Command::Solo(SoloCommand::UsePotion { slot, .. }) if slot == used))?;
                encoder.dispatch_solo(&mut game, &mut decision, &mut native, at).map_err(|e| format!("{e:?}"))?;
            }
            seat = Some(seat_after(&game));
        }
        kind => return Err(format!("solo screen {kind:?}")),
    }
    encoder.encode_solo(&game, decision, &mut native).map_err(|e| format!("{e:?}"))?;
    Ok(Staged { native, seat })
}

/// The seat after the game's clicks, for comparison with the game's own (`players[0]`).
fn seat_after(game: &RunManager) -> SeatFixture {
    let ctx = game.run_ctx();
    let (hp, max_hp) = game.combat().map_or((ctx.hp, ctx.max_hp), |combat| (combat.player().hp, combat.player().max_hp));
    SeatFixture { hp, max_hp, gold: ctx.gold, max_potion_slots: ctx.max_potion_slots,
        potions: ctx.potions.clone(), relics: ctx.relics.iter().map(|r| r.id).collect(),
        deck: ctx.deck.iter().map(|c| (c.id, c.upgraded)).collect() }
}

fn party(spec: &Value, run: RunFixture, relational: bool) -> Result<Staged, String> {
    let seed: u64 = spec["numeric_seed"].as_str().ok_or("numeric_seed")?.parse().map_err(|_| "numeric_seed")?;
    let players = spec["players"].as_array().ok_or("players")?;
    let specs = players.iter().map(|p| Ok(PlayerSpec { net_id: p["net_id"].as_u64().ok_or("net_id")?,
        character: character(p["character"].as_str().ok_or("character")?)? })).collect::<Result<Vec<_>, String>>()?;
    let ascension = spec["ascension"].as_i64().ok_or("ascension")? as i32;
    let mut game = MpRun::from_numeric_seed(seed, &specs, ascension)?;
    let seat = index(&spec["seat"])?;
    let net_id = specs[seat].net_id;
    let screen = &spec["screen"];
    let mut encoder = sts2_policy::native::encoder_for_policy(relational);
    let mut decision = DecisionId { episode: 0, generation: 0, actor: seat as u8 };
    let mut native = Box::new(NativeObsV1::new());
    let click = |game: &mut MpRun, encoder: &mut NativeEncoder, decision: &mut DecisionId, native: &mut NativeObsV1,
        command: Command| -> Result<(), String> {
        encoder.encode_multiplayer(game, *decision, net_id, native).map_err(|e| format!("{e:?}"))?;
        let at = slot(native, *decision, net_id, |binding| binding.command == command)?;
        encoder.dispatch_multiplayer(game, decision, net_id, native, at).map_err(|e| format!("{e:?}"))
    };
    match screen["kind"].as_str() {
        Some("treasure") => {
            let opened = screen["opened"].as_array().ok_or("opened")?.iter().map(|o| o.as_bool().ok_or("opened"))
                .collect::<Result<Vec<_>, _>>()?;
            // A received vote is `[index]` (`[null]` a skip); a seat that has not voted is null.
            let votes = screen["votes"].as_array().ok_or("votes")?.iter().map(|vote| match vote {
                Value::Null => Ok(None),
                Value::Array(choice) if choice.len() == 1 => Ok(Some(if choice[0].is_null() { None } else { Some(index(&choice[0])?) })),
                _ => Err(format!("vote {vote}")),
            }).collect::<Result<Vec<_>, String>>()?;
            game.stage_treasure_fixture(&run, &relics(&screen["relics"])?, &opened, &votes)?;
        }
        Some("shop") => {
            game.stage_shop_fixture(&run, seat, &shop_fixture(&screen["shop"])?)?;
            if screen["removing"] == true { click(&mut game, &mut encoder, &mut decision, &mut native, Command::MpBeginRemoval)?; }
        }
        Some("rest") => {
            game.stage_rest_fixture(&run)?;
            let chosen = index(&screen["chosen"])?;
            let kinds = game.native_rest_options(seat).ok_or("rest options")?.iter()
                .map(|(kind, _)| kind.legacy_id()).collect::<Vec<_>>();
            if serde_json::to_value(&kinds).map_err(|e| e.to_string())? != screen["options"] {
                return Err(format!("the staged rest site offers {kinds:?}, the game {}", screen["options"]));
            }
            click(&mut game, &mut encoder, &mut decision, &mut native, Command::MpRestOption { index: chosen as u32 })?;
        }
        kind => return Err(format!("party screen {kind:?}")),
    }
    encoder.encode_multiplayer(&game, decision, net_id, &mut native).map_err(|e| format!("{e:?}"))?;
    Ok(Staged { native, seat: None })
}

/// The native observation of the spec's screen.
pub fn stage(spec: &Value, relational: bool) -> Result<Staged, String> {
    let players = spec["players"].as_array().ok_or("players")?;
    let run = run_fixture(spec, players.iter().map(seat_fixture).collect::<Result<_, _>>()?)?;
    if players.len() == 1 { solo(spec, run, relational) } else { party(spec, run, relational) }
}

pub fn encode(spec: &Value, live_snapshot: &Value, relational: bool) -> Result<(Encoded, Staged), String> {
    let mut staged = stage(spec, relational)?;
    let snapshot: sts2_native_obs::live::Snapshot = serde_json::from_value(live_snapshot.clone()).map_err(|e| e.to_string())?;
    let native = std::mem::replace(&mut staged.native, Box::new(NativeObsV1::new()));
    Ok((Encoded { native, live: snapshot.encode(relational)? }, staged))
}
