//! Original checkpoint schema projection, outside the learned observation.
//! Unsupported models are exclusions, never copied from an expected snapshot.
use serde_json::{Value,json};
use sts2_sim::{card::Card, combat::Combat, creature::{Creature,Side}, relic::Relic,
    rng::Rng,run::{replay_view::*,NativeEventOffer,NativeShopKind},
    tables::{CardType,RelicId,PotionId,POTION_INFO}};
use crate::folding::CardIdentity;

#[derive(Clone,Debug,PartialEq,Eq)]
pub struct Mismatch { pub code:&'static str, pub path:String }
impl Mismatch {
    pub fn unsupported(path:impl Into<String>)->Self {
        Self{code:"CHECKPOINT_PROJECTION_UNSUPPORTED",path:path.into()}
    }
}
pub type Result<T>=std::result::Result<T,Mismatch>;
pub fn rng(r:&Rng)->Value {json!({"counter":r.counter,"state":r.inner.s})}
pub fn card(c:&Card)->Result<Value> {
    let id=CardIdentity::from_sim(c).map_err(|_|Mismatch::unsupported("card identity"))?;
    Ok(json!({"id":id.id,"upgrade":id.upgrade}))
}
fn cards<'a>(items:impl IntoIterator<Item=&'a Card>)->Result<Value> {
    Ok(Value::Array(items.into_iter().map(card).collect::<Result<_>>()?))
}
fn creature(c:&Creature,id:&str,combat:&Combat)->Result<Value> {
    let powers=c.power_list().iter().map(|&p|{
        let p=&combat.powers[p as usize];
        // Sim power class -> original PowerModel ModelId entry (generated).
        let entry=generated::power_entry(p.id.name())
            .ok_or_else(||Mismatch::unsupported(format!("power {} has no a6cc282c model",p.id.name())))?;
        Ok(json!({"id":entry,"amount":p.amount}))
    }).collect::<Result<Vec<_>>>()?;
    let mut v=json!({"id":id,"hp":c.hp,"max_hp":c.max_hp,"block":c.block,"powers":powers});
    if let Some(ai)=&c.ai {v["rng"]=rng(&ai.rng);}
    Ok(v)
}
mod generated { include!(concat!(env!("OUT_DIR"),"/canonical.rs")); }
/// Literal CanonicalVars (generated from the a6cc282c model capture), as DynamicVarSet BaseValues.
fn canonical(entry:&str,vars:Option<&[(&str,&str)]>)->Result<serde_json::Map<String,Value>> {
    let vars=vars.ok_or_else(||Mismatch::unsupported(format!("{entry} non-literal CanonicalVars")))?;
    Ok(vars.iter().map(|&(k,v)|(k.to_owned(),serde_json::from_str(v).expect("generated numeric literal"))).collect())
}
/// Owner state the relic models read at a checkpoint.
#[derive(Clone,Copy,Default)]
struct Owner<'a> {
    /// A combat whose Hook.AfterCombatEnd has not run, for statuses it resets.
    in_combat:bool,
    /// The owner's seat in that combat.
    combat:Option<(&'a Combat,u8)>,
    potions:bool,
    /// RunState.CurrentMapPoint is one of Map.BossMapPoint.parents.
    boss_parent:bool,
    /// The current room is a boss room: Some(true) at Map.BossMapPoint, Some(false) at the
    /// second boss.
    boss_room:Option<bool>,
    /// `Owner.PlayerCombatState?.TurnNumber ?? 1`: the state survives room exit and is
    /// first created by CombatManager's ResetCombatState.
    turn:i32,
    /// The last AfterRoomEntered room is a RestSiteRoom.
    rest_site:bool,
    /// RunState.TotalFloor.
    floor:i32,
}
impl<'a> Owner<'a> {
    fn live(&self)->Option<(&'a Combat,u8)> {self.combat.filter(|_|self.in_combat)}
}
/// Literal CanonicalVars plus the model's state-backed vars, all of which must be supplied.
fn with_state(entry:&str,state:&[(&str,i32)])->Result<serde_json::Map<String,Value>> {
    let (literals,names)=generated::relic_vars_with_state(entry)
        .ok_or_else(||Mismatch::unsupported(format!("{entry} state-backed CanonicalVars")))?;
    let mut supplied:Vec<_>=state.iter().map(|&(k,_)|k).collect();supplied.sort();
    if supplied!=names {return Err(Mismatch::unsupported(format!("{entry} CanonicalVars state {names:?}")));}
    let mut vars=canonical(entry,Some(literals))?;
    for &(k,v) in state {vars.insert(k.to_owned(),v.into());}
    Ok(vars)
}
/// Checkpoints are decision boundaries: animation-only IsActivating is false.
/// StackCount is always 1: no a6cc282c caller increments it (RelicModel.IncrementStackCount;
/// RelicCmd.Obtain adds each stackable Circlet as its own instance).
fn relic(r:&Relic,o:&Owner)->Result<Value> {
    let in_combat=o.in_combat;
    let name=r.id.name();
    let n=r.counter;
    // EmberTea.cs:19, BoneTea.cs:18, TeaOfDiscourtesy.cs:19 CombatsLeft start; the sim
    // counter is the complementary used count (relics.rs BoneTea/EmberTea hooks).
    let tea=match r.id {RelicId::EmberTea=>Some(5),RelicId::BoneTea|RelicId::TeaOfDiscourtesy=>Some(1),_=>None};
    let mut vars=match tea {
        Some(start)=>with_state(name,&[("Combats",start-n)])?,
        None=>canonical(name,generated::relic_vars(name))?,
    };
    let (mut status,mut display)=("Normal",0);
    let var=|vars:&serde_json::Map<String,Value>,key:&str|vars.get(key).and_then(Value::as_i64).map(|v|v as i32)
        .ok_or_else(||Mismatch::unsupported(format!("{name} var {key}")));
    // Active when the next trigger completes: `count % N == N - 1`.
    let cycle=|count:i32,cards:i32|(count%cards,if count%cards==cards-1 {"Active"}else{"Normal"});
    match r.id {
        // CombatsLeft setter: Disabled once used up; BoneTea/EmberTea DisplayAmount
        // Math.Max(0, CombatsLeft), TeaOfDiscourtesy the RelicModel default 0.
        RelicId::EmberTea|RelicId::BoneTea|RelicId::TeaOfDiscourtesy=>{
            let left=var(&vars,"Combats")?;
            if r.id!=RelicId::TeaOfDiscourtesy {display=left.max(0);}
            if left<=0 {status="Disabled";}
        }
        // PumpkinCandle.cs:26,45: DisplayAmount KindleCount; Disabled at zero.
        RelicId::PumpkinCandle=>{display=n;if n<=0 {status="Disabled";}}
        // LizardTail.cs:33-35, MawBank.cs:36-38 (IsUsedUp), LavaRock.cs:62 (on trigger): flag1.
        RelicId::LizardTail|RelicId::MawBank|RelicId::LavaRock=>if r.flag1 {status="Disabled";},
        // FakeHappyFlower.cs:79-104, Pendulum.cs:80-115: TurnsSeen wraps at Turns
        // (the sim counter); Active one turn before, reset by AfterCombatEnd.
        RelicId::FakeHappyFlower|RelicId::Pendulum=>{
            display=n;if in_combat&&n==var(&vars,"Turns")?-1 {status="Active";}
        }
        // Byrdpip.cs:39,131-134: counter is SwoopsPlayed.
        RelicId::Byrdpip=>{display=n.min(6);if n>=6 {status="Active";}}
        // BrilliantScarf.cs:32,50-54: CardsPlayedThisTurn, zeroed each turn and at combat end.
        RelicId::BrilliantScarf=>{display=n;if n==var(&vars,"Cards")?-1 {status="Active";}}
        // PenNib.cs:27-36,63-90: AttacksPlayed is kept % 10.
        RelicId::PenNib=>(display,status)=cycle(n,10),
        // GalacticDust.cs:23-32,74-99: StarsSpent keeps its remainder below Stars.
        RelicId::GalacticDust=>(display,status)=cycle(n,var(&vars,"Stars")?),
        // WingedBoots.cs:22-28,41,97-99: counter is TimesUsed.
        RelicId::WingedBoots=>{
            status=if n>=3 {"Disabled"}else{"Normal"};display=3-n;vars.insert("Rooms".into(),(3-n).into());
        }
        // HappyFlower.cs:30-45,83-84,101-104: counter is TurnsSeen.
        RelicId::HappyFlower=>{display=n;if in_combat&&n==2 {status="Active";}}
        RelicId::VenerableTeaSet=>if r.flag1 {status="Active";},
        RelicId::FishingRod=>display=n%3, // FishingRod.cs:21 CombatsSeen % Combats
        RelicId::Girya=>display=n, // Girya.cs:25 TimesLifted
        // BookOfFiveRings.cs:22-32: CardsAddedSinceLastTrigger, no Status writes.
        RelicId::BookOfFiveRings=>display=n%5,
        // JossPaper.cs:34-44,61-73: counter is CardsExhausted after the modulo.
        RelicId::JossPaper=>{display=n;if n==4 {status="Active";}}
        // Nunchaku.cs:25-35,74-86 (Cards 10); IronClub.cs:26-38,69-81 (Cards 4): saved totals.
        RelicId::Nunchaku=>(display,status)=cycle(n,10),
        RelicId::IronClub=>(display,status)=cycle(n,4),
        // Kusarigama.cs/Kunai.cs/Shuriken.cs: per-turn attacks, zeroed by BeforeCombatStart,
        // AfterSideTurnEnd and AfterCombatEnd.
        RelicId::Kusarigama|RelicId::Kunai|RelicId::Shuriken=>if in_combat {(display,status)=cycle(n,3);},
        // SwordOfStone.cs:21,27-37: DisplayAmount ElitesDefeated (the sim counter); no Status writes.
        RelicId::SwordOfStone=>display=n,
        // OrnamentalFan.cs:28-98, LetterOpener.cs:27-106: DisplayAmount `count % Cards`; the
        // count survives AfterCombatEnd, which only resets Status (relics.rs fan/opener hooks).
        RelicId::OrnamentalFan|RelicId::LetterOpener=>{
            (display,status)=cycle(n,var(&vars,"Cards")?);
            if !in_combat {status="Normal";}
        }
        // TuningFork.cs:22-34,70-100: SkillsPlayed keeps its remainder below Cards.
        RelicId::TuningFork=>(display,status)=cycle(n,var(&vars,"Cards")?),
        // LastingCandy.cs:28-40: CombatRewardsSeen % 2; no Status writes.
        RelicId::LastingCandy=>display=n%2,
        // Metronome.cs:42,64-124: Min(OrbsChanneled, OrbCount); Active one channel before.
        RelicId::Metronome=>{
            let count=var(&vars,"OrbCount")?;display=n.min(count);if n==count-1 {status="Active";}
        }
        // BeforeCombatStart/AfterRoomEntered -> Active until used, AfterCombatEnd -> Normal:
        // Vambrace.cs (card = TriggeringCard), UnsettlingLamp.cs (flag1 = IsFinishedTriggering),
        // BurningSticks.cs (flag1 = WasUsedThisCombat).
        RelicId::Vambrace=>if in_combat&&r.card.is_none() {status="Active";},
        RelicId::UnsettlingLamp|RelicId::BurningSticks=>if in_combat&&!r.flag1 {status="Active";},
        // RainbowRing.cs:76-120: ActivationCountThisTurn > 0 (flag1).
        RelicId::RainbowRing=>if in_combat&&r.flag1 {status="Active";},
        // ArtOfWar.cs:55-114: AfterEnergyReset -> Active until an Owner attack this turn
        // (flag2), which AfterSideTurnEnd moves to last turn (flag1).
        RelicId::ArtOfWar=>if in_combat&&!r.flag1&&!r.flag2 {status="Active";},
        // Pocketwatch.cs:27,35-48,94-98: CardsPlayedThisTurn; Active while <= CardThreshold.
        RelicId::Pocketwatch=>{display=n;if in_combat&&n<=var(&vars,"CardThreshold")? {status="Active";}}
        // BeltBuckle.cs RefreshStatus: in progress and Owner.Potions empty.
        RelicId::BeltBuckle=>if in_combat&&!o.potions {status="Active";},
        // Pantograph.cs:16-25: AfterRoomEntered marks the boss's parent rooms.
        RelicId::Pantograph=>if o.boss_parent {status="Active";},
        // RedSkull.cs:52-63, MeatOnTheBone.cs:24-65: re-evaluated on in-progress HP changes;
        // RedSkull's AfterCombatEnd and MeatOnTheBone's victory heal leave Normal.
        RelicId::RedSkull=>if let Some((c,seat))=o.live() {
            let cr=c.cr(seat);if cr.hp*100<=cr.max_hp*var(&vars,"HpThreshold")? {status="Active";}
        },
        RelicId::MeatOnTheBone=>if let Some((c,seat))=o.live() {
            let cr=c.cr(seat);if cr.hp<=cr.max_hp*var(&vars,"HpThreshold")?/100 {status="Active";}
        },
        // StoneCalendar.cs:26-49,74-109: DisplayAmount is the Owner's TurnNumber below
        // DamageTurn in progress, else -1; Active through that turn's player side.
        RelicId::StoneCalendar=>{
            display=-1;
            if let Some((c,seat))=o.live() {
                let (turn,at)=(c.players[seat].turn_number,var(&vars,"DamageTurn")?);
                if turn<at {display=turn;}
                if turn==at&&c.side==Side::Player {status="Active";}
            }
        }
        // RippleBasin.cs:26-63: BeforeSideTurnStart -> Active until an Owner attack or
        // BeforeSideTurnEnd.
        RelicId::RippleBasin=>if let Some((c,seat))=o.live() && c.side==Side::Player
            && !c.hist.played_this_turn.iter()
                .any(|&(a,k)|a==seat&&c.cards[k as usize].card_type==CardType::Attack) {status="Active";},
        // SilverCrucible.cs:22-46,85-91: counter TimesUsed, counter2 TreasureRoomsEntered.
        RelicId::SilverCrucible=>{
            display=var(&vars,"Cards")?-n;if n>=var(&vars,"Cards")?&&r.counter2>0 {status="Disabled";}
        }
        // ToyBox.cs:32-79: counter CombatsSeen; used up at Combats * Relics.
        RelicId::ToyBox=>{
            let combats=var(&vars,"Combats")?;display=n%combats;
            if n>=combats*var(&vars,"Relics")? {status="Disabled";}
        }
        // PaelsWing.cs:30-40: counter RewardsSacrificed.
        RelicId::PaelsWing=>display=n%var(&vars,"Sacrifices")?,
        // SilkenTress.cs:24-40,77-83: IsUsed after the first reward, which disables the sim relic.
        RelicId::SilkenTress=>if !r.enabled {status="Disabled";},
        // ThrowingAxe.cs:27-63: Active from combat entry until flag1 (UsedThisCombat).
        RelicId::ThrowingAxe=>if in_combat&&!r.flag1 {status="Active";},
        // VelvetChoker.cs:23-55: CardPlaysStarted by Owner this turn (the sim counter), 0 outside.
        RelicId::VelvetChoker=>if in_combat {display=n;},
        // PaelsFlesh.cs:19,59-91: Active from the Owner's third turn until AfterCombatEnd.
        RelicId::PaelsFlesh=>{display=o.turn;if in_combat&&o.turn>=3 {status="Active";}}
        // PaelsLegion.cs:56-71,170-218: counter Cooldown; DisplayAmount -1 unless cooling down
        // in progress; AfterSideTurnStart sets Active once it reaches 0.
        RelicId::PaelsLegion=>{
            display=-1;
            if in_combat {if n>0 {display=n;}else{status="Active";}}
        }
        // PaelsEye.cs:62-118: Active at the Owner's participating turn start (counter3 is its
        // negation) until an Owner play (flag2) or the extra turn (flag1).
        RelicId::PaelsEye=>if in_combat&&!r.flag1&&!r.flag2&&r.counter3==0 {status="Active";},
        // PaelsTooth.cs:39-50,113-128: counter is the stored card count; Disabled when empty.
        RelicId::PaelsTooth=>{display=n;if n<=0 {status="Disabled";}}
        // RegalPillow.cs:28-55: AfterRoomEntered sets Active in a RestSiteRoom; the Owner's
        // AfterRestSiteHeal (sim flag1, cleared at rest-site entry) sets Normal.
        RelicId::RegalPillow=>if o.rest_site&&!r.flag1 {status="Active";},
        // EmotionChip.cs:21-62: positive unblocked damage to the Owner in progress sets Active
        // (sim flag1); the Owner's AfterPlayerTurnStart and AfterCombatEnd set Normal.
        RelicId::EmotionChip=>if in_combat&&r.flag1 {status="Active";},
        // BathRobes.cs:17-54 (flag1 WasUsed; counter the TotalFloor of the boss room whose
        // BeforeCombatStart used it): the WasUsed setter disables it in that room until the
        // next AfterRoomEntered, which sets Active at the boss parents and Normal elsewhere.
        RelicId::BathRobes=>if r.flag1&&o.boss_room.is_some()&&r.counter==o.floor {status="Disabled";}
            else if o.boss_parent {status="Active";},
        // FakeVenerableTeaSet.cs:25-60: GainEnergyInNextCombat (flag1).
        RelicId::FakeVenerableTeaSet=>if r.flag1 {status="Active";},
        // PollinousCore.cs:27-98: counter TurnsSeen; Active at Turns - 1 until AfterCombatEnd.
        RelicId::PollinousCore=>{display=n;if in_combat&&n==var(&vars,"Turns")?-1 {status="Active";}}
        // WongosMysteryTicket.cs:30,69-79 (counter CombatsFinished, flag1 GaveRelic).
        RelicId::WongosMysteryTicket=>{
            display=5-n;vars.insert("RemainingCombats".into(),(5-n).max(0).into());
            if r.flag1 {status="Disabled";}
        }
        // Wuppy.cs:37,65-96 (event_0113.rs: counter CurrentHp, counter2 MaxHp).
        RelicId::Wuppy=>{
            display=n;var(&vars,"CurrentHp")?;var(&vars,"MaxHp")?;
            vars.insert("CurrentHp".into(),n.into());vars.insert("MaxHp".into(),r.counter2.into());
            if n==0 {status="Disabled";}
        }
        _=>{}
    }
    // Player.cs:528-529 MeltRelic keeps the relic and disables it.
    if r.is_melted {status="Disabled";}
    Ok(json!({"id":name,"status":status,"stacks":1,"display":display,"vars":vars}))
}
pub(crate) fn potion_name(id:PotionId)->String {
    // Original Helpers/StringHelper.cs CamelCaseRegex + Slugify, applied to
    // the catalog's C# type identifier, not a translated/display name.
    let name=POTION_INFO[id.index()].id;
    let mut out=String::new();let mut previous=false;
    for c in name.trim().chars() {
        if c.is_ascii_uppercase()&&previous {out.push('_');}
        if c.is_ascii_alphanumeric()||c=='_' {out.push(c.to_ascii_uppercase());}
        previous=c.is_ascii_alphanumeric();
    }
    out
}
pub(crate) fn potion(id:PotionId)->Result<Value> {
    // No a6cc282c Models/Potions/*.cs writes a DynamicVar BaseValue.
    let name=potion_name(id);
    let vars=canonical(&name,generated::potion_vars(&name))?;
    Ok(json!({"id":name,"queued":false,"vars":vars}))
}
fn bag(pools:&[Vec<RelicId>;4])->Value {
    let mut out=serde_json::Map::new();
    for (name,pool) in ["Common","Uncommon","Rare","Shop"].into_iter().zip(pools) {
        out.insert(name.into(),json!(pool.iter().map(|r|r.name()).collect::<Vec<_>>()));
    }
    Value::Object(out)
}
/// `reward_history` must be independently constructed from native offers and
/// folded selections. It is never the original checkpoint's rewards array.
pub fn project(v:&ReplayCheckpointView<'_>,reward_history:&[Value],local_seat:usize)->Result<Value> {
    if local_seat>=v.seats.len() {return Err(Mismatch::unsupported("local seat"));}
    let r=&v.run.rngs;
    let mut run_rng=serde_json::Map::new();
    for (name,value) in [("UpFront",&r.up_front),("Shuffle",&r.shuffle),
        ("UnknownMapPoint",&r.unknown_map_point),("CombatCardGeneration",&r.combat_card_generation),
        ("CombatPotionGeneration",&r.combat_potion_generation),("CombatCardSelection",&r.combat_card_selection),
        ("CombatEnergyCosts",&r.combat_energy_costs),("CombatTargets",&r.combat_targets),
        ("MonsterAi",&r.monster_ai),("Niche",&r.niche),("CombatOrbGeneration",&r.combat_orbs),
        ("TreasureRoomRelics",&r.treasure_room)] {run_rng.insert(name.into(),rng(value));}
    let mut players=Vec::new();
    // A loss never reaches EndCombatInternal's Hook.AfterCombatEnd (CombatManager.cs:1354-1363
    // ProcessPendingLoss), so the statuses it resets stay at the terminal checkpoint.
    let in_combat=v.combat.is_some_and(|c|!(c.is_over_or_ending()&&c.won));
    let boss_parent=v.map.zip(v.run.coord).is_some_and(|(map,(x,y))|map.points[map.boss as usize]
        .parents.iter().any(|&i|map.points[i as usize].coord==sts2_sim::run::Coord::new(x,y)));
    let boss_room=v.map.zip(v.run.coord).filter(|_|v.room_loaded&&v.run.room_type==sts2_sim::tables::RoomType::Boss)
        .map(|(map,(x,y))|map.points[map.boss as usize].coord==sts2_sim::run::Coord::new(x,y));
    let rest_site=v.room_loaded&&v.run.room_type==sts2_sim::tables::RoomType::RestSite;
    for (seat,p) in v.seats.iter().enumerate() {
        let c=v.player_combat;
        let piles=if let Some(c)=c {
            let player=&c.players[seat as u8];
            [player.hand.as_slice(),player.draw.as_slice(),player.discard.as_slice(),player.exhaust.as_slice()]
                .into_iter().map(|pile|cards(pile.iter().map(|&k|&c.cards[k as usize])))
                .collect::<Result<Vec<_>>>()?
        }else{vec![json!([]);4]};
        let cr=if let Some(c)=c {
            let mut value=creature(c.cr(seat as u8),p.character.name(),c)?;
            // Persistent HP/max HP can change during post-combat rewards while
            // the original room retains its completed combat piles/powers.
            value["hp"]=p.hp.into();value["max_hp"]=p.max_hp.into();value
        }else{json!({"id":p.character.name(),"hp":p.hp,"max_hp":p.max_hp,"block":0,"powers":[]})};
        let owner=Owner{in_combat,combat:v.combat.map(|c|(c,seat as u8)),
            potions:p.potions.iter().any(Option::is_some),boss_parent,boss_room,rest_site,floor:v.run.total_floor,
            turn:v.player_combat.map_or(1,|c|c.players[seat as u8].turn_number)};
        let potions=(0..p.potion_slots).map(|slot|match p.potions.get(slot).copied().flatten() {
            Some(id)=>potion(id),None=>Ok(Value::Null),
        }).collect::<Result<Vec<_>>>()?;
        players.push(json!({"seat":seat,
            "energy":c.map(|c|c.players[seat as u8].energy),"stars":c.map(|c|c.players[seat as u8].stars),
            "hand":piles[0],"draw":piles[1],"discard":piles[2],"exhaust":piles[3],"creature":cr,
            "rng":{"Rewards":rng(p.rng.rewards),"Shops":rng(p.rng.shops),"Transformations":rng(p.rng.transformations),
                "NonCombatGeneration":rng(p.rng.non_combat_generation)},
            "relics":p.relics.iter().map(|r|relic(r,&owner)).collect::<Result<Vec<_>>>()?,
            "potions":potions,"card_rarity_odds":p.card_rarity_odds,"potion_reward_odds":p.potion_reward_odds,
            "relic_bag":bag(p.relic_bag)}));
    }
    let enemies:Vec<_>=v.combat.map(|c|c.enemies.iter().map(|&who|
        creature(c.cr(who),c.cr(who).monster_id,c)).collect::<Result<_>>()).transpose()?.unwrap_or_default();
    let mut next=Vec::new();
    if let Some(map)=v.map && let Some((x,y))=v.run.coord &&
        let Some(point)=map.point(sts2_sim::run::Coord::new(x,y)) {
        next=point.children.iter().map(|&i|{
            let p=map.points[i as usize].coord;vec![p.col,p.row]
        }).collect();next.sort_by_key(|p|p[0]);
    }
    let event_options=v.event.as_ref().map(|e|e.options.iter().map(|o|->Result<Value>{
        let relic=match o.offer {Some(NativeEventOffer::Relic(r))=>Some(r.name()),_=>None};
        let id=if let Some(id)=relic_option_id(o.identity.id.name(),relic) {id?}else{
            // Original Models/Events/SelfHelpBook.cs:53-78,
            // MorphicGrove.cs:33-34, Wellspring.cs:25-26. Typed registry
            // names are not the C# localization keys in checkpoint-v1.
            use sts2_sim::identity::EventOptionId as O;
            let key=match o.identity.id {
                O::SelfHelpBookInitialReadTheBack=>"SELF_HELP_BOOK.pages.INITIAL.options.READ_THE_BACK",
                O::SelfHelpBookInitialReadPassage=>"SELF_HELP_BOOK.pages.INITIAL.options.READ_PASSAGE",
                O::SelfHelpBookInitialReadEntireBook=>"SELF_HELP_BOOK.pages.INITIAL.options.READ_ENTIRE_BOOK",
                O::SelfHelpBookInitialNoOptions=>"SELF_HELP_BOOK.pages.INITIAL.options.NO_OPTIONS",
                O::MorphicGroveInitialGroup=>"MORPHIC_GROVE.pages.INITIAL.options.GROUP",
                O::MorphicGroveInitialLoner=>"MORPHIC_GROVE.pages.INITIAL.options.LONER",
                O::WellspringInitialBottle=>"WELLSPRING.pages.INITIAL.options.BOTTLE",
                O::WellspringInitialBathe=>"WELLSPRING.pages.INITIAL.options.BATHE",
                _=>{
                    // Catalog keys are extracted from original EventOption localization strings.
                    let parts:Vec<_>=o.identity.id.name().split('.').collect();
                    if parts.len()!=3 {return Err(Mismatch::unsupported("event option localization identity"));}
                    return Ok(json!({"id":format!("{}.pages.{}.options.{}",parts[0],parts[1],parts[2]),
                        "enabled":o.enabled,"relic":relic}));
                },
            };
            if e.id==sts2_sim::identity::EventId::SelfHelpBook&&!o.enabled {
                format!("{key}_LOCKED")
            }else{key.to_owned()}
        };
        Ok(json!({"id":id,"enabled":o.enabled,"relic":relic}))
    }).collect::<Result<Vec<_>>>()).transpose()?;
    // The party merchant offers removal once per removable deck card; the original
    // inventory holds one MerchantCardRemovalEntry.
    let mut removal=false;
    let shop=if v.shops.is_empty(){None}else{Some(v.shops[local_seat].iter()
        .filter(|o|o.kind!=NativeShopKind::Removal||!std::mem::replace(&mut removal,true)).map(|o|{
        let (kind,model)=match o.kind {
            NativeShopKind::Card=>("MerchantCardEntry",o.card.map(|c|card(c)).transpose()?.map(|c|c["id"].clone())),
            NativeShopKind::Relic=>("MerchantRelicEntry",o.relic.map(|r|json!(r.name()))),
            // Merchant entries record only the model id; vars are not part of this schema.
            NativeShopKind::Potion=>("MerchantPotionEntry",o.potion.map(|p|json!(potion_name(p)))),
            NativeShopKind::Removal=>("MerchantCardRemovalEntry",None),
        };
        Ok(json!({"kind":kind,"model":model,"price":o.price,"stocked":!o.sold}))
    }).collect::<Result<Vec<_>>>()?)};
    let mut shared=bag(v.shared_relic_bag);
    for (name,pool) in ["Event","Ancient"].into_iter().zip(&v.initial_shared_auxiliary) {
        shared[name]=unclaimed(pool,|id|v.seats.iter().any(|s|s.relics.iter().any(|r|r.id==id)));
    }
    let mut out=json!({"contract":"sts2-replay-checkpoint-v1","run_rng":run_rng,"players":players,
        "enemies":enemies,"round":v.combat.map(|c|c.round),"room":v.room_loaded.then(||{
            if v.act_floor==0 && v.run.act_index>0 && v.run.coord.is_none() && v.room_model.is_none() {
                "Map".to_owned()
            }else{format!("{:?}",v.run.room_type)}
        }),
        "model":v.room_model,"coord":v.run.coord.map(|(x,y)|[x,y]),"next":next,
        "rewards":reward_history,"shared_relic_bag":shared,
        "event_rng":v.event.as_ref().map(|e|rng(&e.rng)),"event_options":event_options,"shop":shop});
    normalize(&mut out);
    Ok(out)
}
pub fn project_state(v:&ReplayCheckpointView<'_>,history:&[Value],local_seat:usize)->Result<Value> {
    let mut players=Vec::new();
    for (seat,p) in v.seats.iter().enumerate() {
        players.push(json!({"seat":seat,"hp":p.hp,"gold":p.gold,"deck_size":p.deck.len(),
            "deck":cards(p.deck)?,"relics":p.relics.iter().map(|r|r.id.name()).collect::<Vec<_>>(),
            "potions":(0..p.potion_slots).map(|i|p.potions.get(i).copied().flatten()
                .map(potion_name)).collect::<Vec<_>>()}));
    }
    Ok(json!({"act":v.run.act_index+1,"floor":v.run.total_floor,"players":players,
        "replay":project(v,history,local_seat)?}))
}
/// EventModel.cs:514-529 RelicOption keys (Neow, Tezcatara and other ancients): every 0.114.0
/// caller keeps the default INITIAL page. None when `name` is not a relic option identity.
fn relic_option_id(name:&str,relic:Option<&str>)->Option<Result<String>>{
    let event=name.strip_suffix(".{pageName}.{relic.Id.Entry}")?;
    Some(relic.map(|relic|format!("{event}.pages.INITIAL.options.{relic}"))
        .ok_or_else(||Mismatch::unsupported("event relic option without a relic")))
}
/// RelicCmd.cs:27-31 removes an obtained relic from every shared deque; nothing pulls the
/// Event/Ancient deques, so they are the initial pools minus relics a seat obtained.
fn unclaimed(pool:&[RelicId],owned:impl Fn(RelicId)->bool)->Value{
    json!(pool.iter().filter(|&&id|!owned(id)).map(|r|r.name()).collect::<Vec<_>>())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ancient_relic_options_use_their_event_localization_key() {
        assert_eq!(relic_option_id("TEZCATARA.{pageName}.{relic.Id.Entry}",Some("NUTRITIOUS_SOUP")).unwrap().unwrap(),
            "TEZCATARA.pages.INITIAL.options.NUTRITIOUS_SOUP");
        assert_eq!(relic_option_id("NEOW.{pageName}.{relic.Id.Entry}",Some("LAVA_ROCK")).unwrap().unwrap(),
            "NEOW.pages.INITIAL.options.LAVA_ROCK");
        assert!(relic_option_id("TEZCATARA.{pageName}.{relic.Id.Entry}",None).unwrap().is_err());
        assert!(relic_option_id("STONE_OF_ALL_TIME.INITIAL.LIFT",None).is_none());
    }
    #[test]
    fn shared_ancient_pool_drops_relics_a_seat_obtained() {
        let pool=[RelicId::ToyBox,RelicId::PaelsTooth,RelicId::SilverCrucible];
        assert_eq!(unclaimed(&pool,|id|id==RelicId::PaelsTooth),json!(["TOY_BOX","SILVER_CRUCIBLE"]));
    }
    #[test]
    fn joss_paper_projects_its_source_status_display_and_vars() {
        // JossPaper.cs:34-44,61-73,96-100 (a6cc282c): ExhaustAmount 5, CardsVar(1);
        // Active one exhaust before the threshold.
        let mut r=Relic::new(RelicId::JossPaper);r.counter=4;
        assert_eq!(relic(&r,&at(false)).unwrap(),json!({"id":"JOSS_PAPER","status":"Active","stacks":1,
            "display":4,"vars":{"Cards":1,"ExhaustAmount":5}}));
        // FreePowerPower.cs is ModelId FREE_POWER_POWER, not the sim key plus a suffix.
        assert_eq!(generated::power_entry("FREE"),Some("FREE_POWER_POWER"));
    }
    #[test]
    fn latched_relics_project_their_source_status() {
        // RegalPillow.cs:39-55: Active on rest-site entry until the Owner's rest-site heal.
        let mut r=Relic::new(RelicId::RegalPillow);
        assert_eq!(relic(&r,&Owner{rest_site:true,..at(false)}).unwrap()["status"],"Active");
        assert_eq!(relic(&r,&at(false)).unwrap()["status"],"Normal");
        r.flag1=true;
        assert_eq!(relic(&r,&Owner{rest_site:true,..at(false)}).unwrap()["status"],"Normal");
        // EmotionChip.cs:23-36: Active after unblocked damage in progress.
        let mut r=Relic::new(RelicId::EmotionChip);
        assert_eq!(relic(&r,&at(true)).unwrap()["status"],"Normal");
        r.flag1=true;
        assert_eq!(relic(&r,&at(true)).unwrap()["status"],"Active");
    }
    /// No PlayerCombatState yet: `TurnNumber ?? 1`.
    fn at(in_combat:bool)->Owner<'static> {Owner{in_combat,turn:1,..Owner::default()}}
    #[test]
    fn counting_relics_project_their_source_threshold_status() {
        // TuningFork.cs:39-43,62-73: CardsVar(10), BlockVar(7); Active at SkillsPlayed 9.
        let mut r=Relic::new(RelicId::TuningFork);r.counter=9;
        assert_eq!(relic(&r,&at(false)).unwrap(),json!({"id":"TUNING_FORK","status":"Active","stacks":1,
            "display":9,"vars":{"Block":7,"Cards":10}}));
        // Metronome.cs:42-47,111-124: DamageVar(30), OrbCount 7; Active at 6, display capped at 7.
        let mut r=Relic::new(RelicId::Metronome);r.counter=6;
        assert_eq!(relic(&r,&at(true)).unwrap(),json!({"id":"METRONOME","status":"Active","stacks":1,
            "display":6,"vars":{"Damage":30,"OrbCount":7}}));
        r.counter=9;
        assert_eq!((relic(&r,&at(true)).unwrap()["display"].clone()),json!(7));
        // Pocketwatch.cs:29-33,94-98: CardThreshold 3 is inclusive; Normal out of combat.
        let mut r=Relic::new(RelicId::Pocketwatch);r.counter=3;
        assert_eq!(relic(&r,&at(true)).unwrap()["status"],"Active");
        r.counter=4;
        assert_eq!(relic(&r,&at(true)).unwrap()["status"],"Normal");
        // BeltBuckle.cs RefreshStatus: Active only in progress with no potion.
        let r=Relic::new(RelicId::BeltBuckle);
        assert_eq!(relic(&r,&at(true)).unwrap()["status"],"Active");
        assert_eq!(relic(&r,&Owner{potions:true,..at(true)}).unwrap()["status"],"Normal");
        // StoneCalendar.cs:30-33: DisplayAmount -1 outside combat.
        assert_eq!(relic(&Relic::new(RelicId::StoneCalendar),&at(false)).unwrap()["display"],-1);
    }
    #[test]
    fn ancient_relics_project_their_source_counters() {
        // ToyBox.cs:81-85: Relics 5, Combats 3; IsUsedUp at 15 combats.
        let mut r=Relic::new(RelicId::ToyBox);r.counter=14;
        assert_eq!(relic(&r,&at(false)).unwrap(),json!({"id":"TOY_BOX","status":"Normal","stacks":1,
            "display":2,"vars":{"Combats":3,"Relics":5}}));
        r.counter=15;
        assert_eq!(relic(&r,&at(false)).unwrap()["status"],"Disabled");
        // SilverCrucible.cs:22-31,46-48: CardsVar(3); used up after three rewards and a treasure room.
        let mut r=Relic::new(RelicId::SilverCrucible);r.counter=3;
        assert_eq!((relic(&r,&at(false)).unwrap()["display"].clone(),relic(&r,&at(false)).unwrap()["status"].clone()),
            (json!(0),json!("Normal")));
        r.counter2=1;
        assert_eq!(relic(&r,&at(false)).unwrap()["status"],"Disabled");
        // PaelsTooth.cs:53-57: CardsVar(5) and StringVar CardTitles (DynamicVar base 0).
        let mut r=Relic::new(RelicId::PaelsTooth);r.counter=4;
        assert_eq!(relic(&r,&at(false)).unwrap(),json!({"id":"PAELS_TOOTH","status":"Normal","stacks":1,
            "display":4,"vars":{"CardTitles":0,"Cards":5}}));
        // PaelsFlesh.cs:19: TurnNumber, or 1 before any PlayerCombatState.
        assert_eq!(relic(&Relic::new(RelicId::PaelsFlesh),&at(false)).unwrap()["display"],1);
        assert_eq!(relic(&Relic::new(RelicId::PaelsFlesh),&Owner{turn:3,..at(true)}).unwrap()["status"],"Active");
    }
    #[test]
    fn event_relics_project_their_source_state() {
        // Wuppy.cs:59-96: MaxHpVar(0), CurrentHp 0, replaced by the saved properties.
        let mut r=Relic::new(RelicId::Wuppy);r.counter=25;r.counter2=60;
        assert_eq!(relic(&r,&at(false)).unwrap(),json!({"id":"WUPPY","status":"Normal","stacks":1,
            "display":25,"vars":{"CurrentHp":25,"MaxHp":60}}));
        // WongosMysteryTicket.cs:30-36,69-76: RepeatVar(3); RemainingCombats clamps at 0, the
        // display does not.
        let mut r=Relic::new(RelicId::WongosMysteryTicket);r.counter=6;r.flag1=true;
        assert_eq!(relic(&r,&at(false)).unwrap(),json!({"id":"WONGOS_MYSTERY_TICKET","status":"Disabled",
            "stacks":1,"display":-1,"vars":{"RemainingCombats":0,"Repeat":3}}));
        // BathRobes.cs:17-54: Disabled only in the boss room that used it (counter = its
        // TotalFloor); a later act's boss room or the second boss room re-enters as Normal,
        // boss parent rooms as Active.
        let mut r=Relic::new(RelicId::BathRobes);r.flag1=true;r.counter=17;
        assert_eq!(relic(&r,&Owner{boss_room:Some(true),floor:17,..at(true)}).unwrap()["status"],"Disabled");
        assert_eq!(relic(&r,&Owner{boss_room:Some(true),floor:34,..at(true)}).unwrap()["status"],"Normal");
        assert_eq!(relic(&r,&Owner{boss_room:Some(false),floor:18,..at(true)}).unwrap()["status"],"Normal");
        assert_eq!(relic(&r,&Owner{boss_parent:true,floor:33,..at(false)}).unwrap()["status"],"Active");
    }
    #[test]
    fn used_up_tea_projects_its_state_backed_combats_var_and_disabled_status() {
        // EmberTea.cs:19-52: CombatsLeft 5 counts down; its setter writes the Combats var
        // and disables the relic at zero; DisplayAmount Math.Max(0, CombatsLeft).
        let mut r=Relic::new(RelicId::EmberTea);r.counter=5;
        let v=relic(&r,&at(false)).unwrap();
        assert_eq!((&v["status"],&v["display"],&v["vars"]["Combats"]),(&json!("Disabled"),&json!(0),&json!(0)));
        r.counter=2;
        assert_eq!(relic(&r,&at(false)).unwrap()["vars"]["Combats"],3);
        // Circlet.cs IsStackable, but no caller increments StackCount: each instance is 1.
        assert_eq!(relic(&Relic::new(RelicId::Circlet),&at(false)).unwrap()["stacks"],1);
        for id in [RelicId::BoneTea,RelicId::TeaOfDiscourtesy,RelicId::PumpkinCandle,RelicId::LizardTail,
            RelicId::MawBank,RelicId::LavaRock,RelicId::FakeHappyFlower,RelicId::Pendulum,RelicId::Byrdpip,
            RelicId::BrilliantScarf,RelicId::PenNib,RelicId::GalacticDust,RelicId::Shuriken,
            RelicId::OrnamentalFan,RelicId::LetterOpener,RelicId::SwordOfStone,RelicId::ArtOfWar,
            RelicId::BeltBuckle,RelicId::BurningSticks,RelicId::LastingCandy,RelicId::MeatOnTheBone,
            RelicId::Metronome,RelicId::Pantograph,RelicId::Pocketwatch,RelicId::RainbowRing,
            RelicId::RedSkull,RelicId::RippleBasin,RelicId::StoneCalendar,RelicId::TuningFork,
            RelicId::UnsettlingLamp,RelicId::Vambrace,RelicId::SilverCrucible,RelicId::ToyBox,
            RelicId::PaelsWing,RelicId::SilkenTress,RelicId::ThrowingAxe,RelicId::VelvetChoker,
            RelicId::PaelsFlesh,RelicId::PaelsLegion,RelicId::PaelsEye,RelicId::PaelsTooth,
            RelicId::BathRobes,RelicId::FakeVenerableTeaSet,RelicId::PollinousCore,
            RelicId::WongosMysteryTicket,RelicId::Wuppy] {
            for in_combat in [false,true] {
                relic(&Relic::new(id),&at(in_combat)).unwrap_or_else(|e|panic!("{id:?}: {e:?}"));
            }
        }
    }
}
/// Normalize only source-schema representation differences, never tolerances.
pub fn normalize(v:&mut Value) {
    match v {
        Value::Array(a)=>a.iter_mut().for_each(normalize),
        Value::Object(o)=>{
            o.retain(|k,v|!v.is_null() || !matches!(k.as_str(),
                "rng"|"round"|"energy"|"stars"|"room"|"model"|"coord"|"event_rng"|"event_options"|"shop"|"gold"|"relic"));
            for (k,v) in o {
                if matches!(k.as_str(),"card_rarity_odds"|"potion_reward_odds") {
                    if let Some(n)=v.as_f64() {*v=json!(f64::from(n as f32));}
                }else{normalize(v);}
            }
        }
        _=>{}
    }
}
pub fn compare(actual:&Value,expected:&Value)->Result<()> {
    let mut expected=expected.clone();normalize(&mut expected);
    fn walk(a:&Value,b:&Value,path:String)->Result<()> {
        match (a,b) {
            (Value::Object(a),Value::Object(b))=>{
                if a.keys().ne(b.keys()) {
                    #[cfg(test)]
                    eprintln!("checkpoint {path:?}: native-only={:?}; DLL-only={:?}",
                        a.iter().filter(|(k, _)| !b.contains_key(*k)).collect::<Vec<_>>(),
                        b.iter().filter(|(k, _)| !a.contains_key(*k)).collect::<Vec<_>>());
                    return Err(Mismatch{code:"CHECKPOINT_FIELD_SET_MISMATCH",path});
                }
                for (k,v) in a {walk(v,&b[k],format!("{path}/{}",k.replace('~',"~0").replace('/',"~1")))?;}
            }
            (Value::Array(a),Value::Array(b))=>{
                if a.len()!=b.len(){return Err(Mismatch{code:"CHECKPOINT_LENGTH_MISMATCH",path});}
                for (i,(a,b)) in a.iter().zip(b).enumerate(){walk(a,b,format!("{path}/{i}"))?;}
            }
            _=>if a!=b {return Err(Mismatch{code:"CHECKPOINT_DIVERGENCE",path});},
        }
        Ok(())
    }
    walk(actual,&expected,String::new())
}
