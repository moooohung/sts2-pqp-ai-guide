//! Debug-injected FullRunOracle/TraversalProbe lane, NOT human replay certification.
use super::*;
use serde_json::{Value, json};

fn card(c: &Card) -> Value {
    json!({"id": c.id.name().strip_suffix("_CARD").unwrap_or(c.id.name()), "upgrade": u8::from(c.upgraded)})
}

fn check(m: &RunManager, d: &Value, step: u64) {
    let r = m.run_ctx();
    let (hp,max_hp)=m.combat().filter(|_|m.phase==RunPhase::Combat).map_or((r.hp,r.max_hp),|c|(c.player().hp,c.player().max_hp));
    for (key, actual) in [("hp",hp),("max_hp",max_hp),("gold",r.gold),
        ("floor",r.total_floor),("act_index",r.act_index)] {
        assert_eq!(json!(actual), d[key], "step {step} {key}");
    }
    assert_eq!(json!(r.deck.iter().map(card).collect::<Vec<_>>()),d["deck"],"step {step} deck");
    assert_eq!(json!(r.relics.iter().map(|r|r.id.name()).collect::<Vec<_>>()),d["relics"],"step {step} relics");
    let expected_potions:Vec<_>=d["potions"].as_array().unwrap().iter().map(|p|p.as_str().map(|s|
        PotionId::ALL.into_iter().find(|p|p.name().eq_ignore_ascii_case(&s.replace('_',""))).expect("captured potion"))).collect();
    let mut slots=r.potions.clone();slots.resize(r.max_potion_slots as usize,None);
    assert_eq!(slots,expected_potions,"step {step} potions");
    for (name,rng) in [("UpFront",&r.rngs.up_front),("Shuffle",&r.rngs.shuffle),
        ("UnknownMapPoint",&r.rngs.unknown_map_point),("CombatCardGeneration",&r.rngs.combat_card_generation),
        ("CombatPotionGeneration",&r.rngs.combat_potion_generation),("CombatCardSelection",&r.rngs.combat_card_selection),
        ("CombatEnergyCosts",&r.rngs.combat_energy_costs),("CombatTargets",&r.rngs.combat_targets),
        ("MonsterAi",&r.rngs.monster_ai),("Niche",&r.rngs.niche),("TreasureRoomRelics",&r.rngs.treasure_room),
        ("CombatOrbGeneration",&r.rngs.combat_orbs),
        ("Rewards",&r.rngs.rewards),("Shops",&r.rngs.shops),("Transformations",&r.rngs.transformations),
        ("NonCombatGeneration",&r.rngs.non_combat_generation)] {
        let streams=if matches!(name,"Rewards"|"Shops"|"Transformations"|"NonCombatGeneration") {&d["player_rng"]}else{&d["run_rng"]};
        assert_eq!(json!({"counter":rng.counter,"state":rng.inner.s}),streams[name],"step {step} {name}");
    }
    if let Some(c)=m.combat().filter(|_|d["combat"].is_object()) {
        let expected=&d["combat"];
        assert_eq!(json!(c.round),expected["round"],"step {step} round");
        assert_eq!(json!(c.players[0].energy),expected["energy"],"step {step} energy");
        for (name,pile) in [("Hand",c.players[0].hand.as_slice()),("Draw",c.players[0].draw.as_slice()),
            ("Discard",c.players[0].discard.as_slice()),("Exhaust",c.players[0].exhaust.as_slice()),("Play",c.players[0].play.as_slice())] {
            assert_eq!(json!(pile.iter().map(|&k|card(&c.cards[k as usize])).collect::<Vec<_>>()),expected["piles"][name],"step {step} pile {name}");
        }
        assert_eq!(c.enemies.len(),expected["enemies"].as_array().unwrap().len(),"step {step} enemy count");
        for (i,&who) in c.enemies.iter().enumerate() {
            let cr=c.cr(who);let e=&expected["enemies"][i];
            for (key,value) in [("hp",cr.hp),("max_hp",cr.max_hp),("block",cr.block)] {
                assert_eq!(json!(value),e[key],"step {step} enemy {i} {key}");
            }
        }
    }
}

#[test]
#[ignore = "requires STS2_SOLO_FULLRUN_ORACLE (untouched a6cc282c TraversalProbe JSONL)"]
fn original_0113_solo_fullrun_oracle() {
    let text=std::fs::read_to_string(std::env::var("STS2_SOLO_FULLRUN_ORACLE").unwrap()).unwrap();
    let rows:Vec<Value>=text.lines().map(|l|serde_json::from_str(l).unwrap()).collect();
    let p=&rows[0];
    assert_eq!(p["dll_sha256"].as_str().unwrap().to_ascii_lowercase(),"a6cc282c52b96ad2e01d5692b1144b33aa8e3ba4e969582f648ecb13b2f751d7");
    let character=Character::ALL.into_iter().find(|c|Some(c.name())==p["character"].as_str()).unwrap();
    let mut m=RunManager::from_numeric_seed(crate::rng::deterministic_hash64(p["seed"].as_str().unwrap()),
        RunOptions{ascension:p["ascension"].as_i64().unwrap() as i32,
            number_of_runs:crate::run::mp::MpUnlockState::all().number_of_runs,..Default::default()},character);
    // Declared oracle injection only; no checkpoint state or RNG restoration.
    let hp=p["durable_hp"].as_str().unwrap().parse().unwrap();
    m.run_ctx_mut().max_hp=hp;m.run_ctx_mut().hp=hp;
    for row in rows.iter().filter(|r|r["type"]=="initial"||r["type"]=="decision") {
        let step=row["step"].as_u64().unwrap();
        if row["type"]=="decision" {
            let a=&row["action"];let kind=a["kind"].as_str().unwrap();
            eprintln!("step {step} {kind} {}",a["id"]);
            if kind=="next_act" {
                if m.awaiting_next_act {m.skip_card_reward().unwrap();}
                check(&m,&row["data"],step);
                continue;
            }
            if kind=="card_reward" {
                let ordinal=a["card_reward_ordinal"].as_u64().unwrap_or(0) as usize;
                let target=m.reward.items.iter().enumerate().filter(|(_,r)|matches!(r.kind,RewardItemKind::Card{..})).nth(ordinal).unwrap().0;
                let remaining=m.ordered_remaining_reward_indices().iter().position(|&i|i==target).unwrap();
                m.open_reward(remaining).unwrap();
            }
            if kind=="move" && m.phase==RunPhase::CardReward { m.skip_reward_set().unwrap(); }
            if kind=="move" && m.phase==RunPhase::Treasure {m.proceed_treasure().unwrap();}
            if kind=="treasure" && !m.options.legacy_reward_modals {m.open_treasure_chest().unwrap();}
            let actions=m.available_actions();
            let id=a["id"].as_str().unwrap_or("");
            let hand_index=if kind=="play" {
                m.combat().unwrap().players[0].hand.iter().enumerate()
                    .filter(|(_,k)|card(&m.combat().unwrap().cards[**k as usize])["id"]==id)
                    .nth(a["occurrence"].as_u64().unwrap() as usize).map(|(i,_)|i)
            } else {None};
            let picked=match kind {
                "event"=>actions.iter().filter(|x|x.kind==RunActionKind::EventChoice).find(|x|{
                    if id.starts_with("NEOW.") {
                        return x.option_id.and_then(|o|m.observation_neow_relic(o)).is_some_and(|r|id.ends_with(r.name()));
                    }
                    if let Some(relic)=x.option_id.and_then(|o|m.observation_ancient_relic(o)) {return id.ends_with(relic.name());}
                    if let super::super::events::native_identity::EventParameter::Relic(relic)=x.event_option_id.unwrap().parameter {return id.ends_with(relic.name());}
                    if let Some(event)=&m.current_event {
                        if let Some(i)=event.options.iter().position(|o|Some(o.option_id)==x.event_option_id) {
                            if let Some(relic)=event.relics.get(i) {return id.ends_with(relic.name());}
                        }
                    }
                    let parts:Vec<_>=x.event_option_id.unwrap().id.name().split('.').collect();
                    parts.len()==3&&format!("{}.pages.{}.options.{}",parts[0],parts[1],parts[2])==id
                }),
                "move"=>actions.iter().find(|x|x.kind==RunActionKind::Move&&x.coord==Some(Coord::new(a["col"].as_i64().unwrap() as i32,a["row"].as_i64().unwrap() as i32))),
                "play"=>actions.iter().filter(|x|x.kind==RunActionKind::PlayCard&&x.hand_index==hand_index)
                    .find(|x|x.target_index.map(|i|u64::from(m.combat().unwrap().cr(m.combat().unwrap().enemies[i]).combat_id))==a["target_id"].as_u64()||a["target_id"].is_null()),
                "end_turn"=>actions.iter().find(|x|x.kind==RunActionKind::EndTurn),
                "rest"=>actions.iter().find(|x|x.kind==RunActionKind::RestOption&&x.rest_option.is_some_and(|k|format!("{k:?}").to_uppercase()==id)),
                "treasure"=>actions.iter().find(|x|x.kind==RunActionKind::Collect),
                "potion"=>actions.iter().find(|x|x.kind==RunActionKind::UsePotion&&x.slot_index==a["index"].as_u64().map(|v|v as usize)
                    && (a["target_id"].as_u64().is_none_or(|id|id==0)||x.target_index.map(|i|u64::from(m.combat().unwrap().cr(m.combat().unwrap().enemies[i]).combat_id))==a["target_id"].as_u64())),
                "card_reward"=>actions.iter().find(|x|x.kind==RunActionKind::PickCard&&x.card_id.is_some_and(|c|c.name().strip_suffix("_CARD").unwrap_or(c.name())==id)),
                "potion_reward"=>actions.iter().find(|x|x.kind==RunActionKind::PickPotion),
                "leave_shop"=>actions.iter().find(|x|x.kind==RunActionKind::LeaveShop),
                "buy_card"=>actions.iter().find(|x|x.kind==RunActionKind::BuyCard&&x.card_id.is_some_and(|c|c.name().strip_suffix("_CARD").unwrap_or(c.name())==id)),
                "remove_card"=>actions.iter().find(|x|x.kind==RunActionKind::RemoveCard),
                "other_reward"=>actions.iter().find(|x|x.kind==RunActionKind::PickSpecialCard),
                "relic_reward"=>actions.iter().find(|x|x.kind==RunActionKind::PickRelicReward),
                _=>panic!("harness unsupported parent kind {kind} at step {step}"),
            }.copied().unwrap_or_else(||panic!("step {step}: recorded input unavailable: {a}; unported {:?}; actions {actions:?}; reward {:?}",m.unported,m.reward));
            m.take_action(picked).unwrap();
            // The oracle's synchronous TestMode reward selector accepts custom potion offers.
            if kind=="event" && !a["children"].as_array().unwrap().iter().any(|c|c["kind"]=="potion_reward") {
                while let Some(ordinal)=m.ordered_remaining_reward_indices().iter().position(|&i|
                    matches!(m.reward.items[i].kind,RewardItemKind::Potion(_))) {
                    if m.can_procure_potion(){m.pick_potion(Some(ordinal)).unwrap();}
                    else {let i=m.remaining_reward_index(ordinal).unwrap();m.reward.active=Some(i);m.skip_active_reward(false).unwrap();}
                }
            }
            for choice in a["choices"].as_array().unwrap() {
                let selected:Vec<_>=choice["selected"].as_array().unwrap().iter().map(|i|i.as_u64().unwrap() as usize).collect();
                if let Some(choice_view)=m.run_choice.as_ref() {
                    let options:Vec<_>=choice_view.candidates.iter().map(|&i|card(&m.run_ctx().deck[i])).collect();
                    assert_eq!(json!(options),choice["options"],"step {step} deck selector");
                    for index in selected {m.take_run_choice(index).unwrap();}
                } else if let Some(modal)=m.pending_run_choice.take() {
                    let options:Vec<_>=modal.options.iter().map(|o|card(modal.reward_cards.iter().chain(m.run_ctx().deck.iter()).find(|c|c.instance_id==o.instance_id).unwrap())).collect();
                    assert_eq!(json!(options),choice["options"],"step {step} selector");
                    m.apply_run_choice(modal,&selected).unwrap();
                } else {
                    let options=m.combat().unwrap().choice_options.iter().map(|&k|card(&m.combat().unwrap().cards[k as usize])).collect::<Vec<_>>();
                    assert_eq!(json!(options),choice["options"],"step {step} combat selector");
                    for index in selected {
                        let action=m.available_actions().into_iter().find(|x|x.kind==RunActionKind::Choose&&x.index==Some(index)).unwrap();
                        m.take_action(action).unwrap();
                    }
                    if let Some(confirm)=m.available_actions().into_iter().find(|x|x.kind==RunActionKind::ConfirmChoice) {m.take_action(confirm).unwrap();}
                }
            }
            for child in a["children"].as_array().unwrap() {
                if child["kind"]=="crystal_cell" {
                    let action=m.available_actions().into_iter().find(|a|a.event_option_id.is_some_and(|id|
                        matches!(id.parameter,super::super::events::native_identity::EventParameter::Sphere{big,x,y}
                            if big==(child["id"]=="big")&&u64::from(x)==child["col"].as_u64().unwrap()&&u64::from(y)==child["row"].as_u64().unwrap()))).unwrap();
                    m.take_action(action).unwrap();
                    continue;
                }
                if child["kind"]=="potion_reward" {
                    let ordinal=m.ordered_remaining_reward_indices().iter().position(|&i|matches!(m.reward.items[i].kind,RewardItemKind::Potion(_))).unwrap();
                    if m.can_procure_potion(){m.pick_potion(Some(ordinal)).unwrap();}
                    else {let i=m.remaining_reward_index(ordinal).unwrap();m.reward.active=Some(i);m.skip_active_reward(false).unwrap();}
                    continue;
                }
                assert_eq!(child["kind"],"card_reward","unported child reward");
                if let Some(open)=m.available_actions().into_iter().find(|x|x.kind==RunActionKind::OpenReward&&x.reward_type==Some("CARD")) {m.take_action(open).unwrap();}
                let pick=m.available_actions().into_iter().find(|x|x.kind==RunActionKind::PickCard&&x.card_id.is_some_and(|id|card(&Card::from_factory(id,false,0).unwrap())["id"]==child["id"])).unwrap();
                m.take_action(pick).unwrap();
            }
            // TraversalProbe's reward presentation automatically selects GoldReward before emitting.
            while let Some(ordinal)=m.ordered_remaining_reward_indices().iter().position(|&i|
                matches!(m.reward.items[i].kind,RewardItemKind::Gold(_))) {
                m.collect_gold_reward(ordinal).unwrap();
            }
            if m.pending_run_choice.as_ref().is_some_and(|c|c.options.len()==1&&c.min_choices==1&&c.max_choices==1) {
                let choice=m.pending_run_choice.take().unwrap();m.apply_run_choice(choice,&[0]).unwrap();
            }
        }
        check(&m,&row["data"],step);
    }
    let summary=rows.last().unwrap();
    assert_eq!(summary["type"],"summary");
    assert_eq!(summary["status"],"target_boss_defeated");
    assert_eq!(summary["steps"].as_u64(),rows.iter().filter(|r|r["type"]=="decision").last().unwrap()["step"].as_u64());
    assert_eq!(summary["bosses_defeated"],3);
    assert_eq!(m.current_act,2);
    assert!(m.combat().unwrap().is_over&&m.combat().unwrap().won);
}

#[test]
fn sold_card_retains_cost_and_jungle_maze_retains_final_rng() {
    let mut m=review_tests::manager();
    m.enter_shop(MapPointType::Shop).unwrap();
    m.run_ctx_mut().gold=10000;
    let price=m.shop.cards[0].price;
    m.buy_shop_card(0).unwrap();
    assert_eq!(m.shop.cards[0].price,price);
    assert!(m.shop.cards[0].card.is_none());
    let mut event=EventState::new(EventId::JungleMazeAdventure,Rng::new(1));
    event.ints[0]=150;
    event.options.push(EventOption::new("solo","", ""));
    m.current_event=Some(event);m.phase=RunPhase::Event;
    let mut expected=m.current_event.as_ref().unwrap().rng.clone();
    expected.shuffle(&mut [0,1,2]);
    m.take_event_choice("solo").unwrap();
    assert_eq!(m.replay_event.as_ref().unwrap().rng,expected);
}
