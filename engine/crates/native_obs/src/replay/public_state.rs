//! Presentation-only state; never export generic private relic counters.
use serde_json::{Value, json};
use sts2_sim::{combat::Combat, relic::Relic};
use sts2_sim::{run::NativeEventOffer, tables::{CardId, CardType, PotionRarity, POTION_INFO}};

pub(super) fn settlement(source:&super::RealSource<'_>,actor:u8)->Result<Value,String> {
    let phase=source.phase(actor);
    let combat=source.game.combat().filter(|_|phase=="COMBAT");
    let players=source.inventory["seats"].as_array().ok_or("missing public settlement seats")?
        .iter().enumerate().map(|(owner,seat)| {
            let mut player=json!({"actor":owner,"character":match &source.game {
                super::Game::Solo(g)=>g.native_character().name(),
                super::Game::Party(g)=>g.roster.players()[owner].character.name(),
            }});
            for key in ["hp","max_hp","mhp","gold","relics","relic_state","pot","ps","pv"] {
                if let Some(value)=seat.get(key) {player[key]=value.clone();}
            }
            if let Some(c)=combat {super::combat_player_public(c,owner as u8,&mut player);}
            player
        }).collect::<Vec<_>>();
    let mut state=json!({"ph":phase,"fl":source.floor,"act":source.inventory["act"],
        "party_size":source.seats,"actor":actor,"players":players});
    if let Some(c)=combat {
        state["turn"]=json!(c.round);state["foes"]=json!(super::foes(c,actor));
        state["foe_ids"]=json!(c.enemies.as_slice());
        state["summons"]=json!((0..source.seats).flat_map(|owner|super::pets(c,owner as u8)).collect::<Vec<_>>());
    }
    Ok(state)
}

pub(super) fn event_offer(offer:Option<NativeEventOffer>, detail:(Option<CardId>,Option<CardType>), option:&mut Value) {
    match offer {
        Some(NativeEventOffer::Pool(pool))=>option["pool_id"]=json!(pool.name()),
        Some(NativeEventOffer::Potion(potion))=>{
            let rarity=POTION_INFO[potion.index()].rarity;
            option["event_option_key"]=json!("POTION");
            option["potion_id"]=json!(potion.name());
            option["potion_rarity"]=json!(rarity.name());
            option["card_rarity"]=json!(match rarity {
                PotionRarity::Common|PotionRarity::Token=>"Common",
                PotionRarity::Uncommon=>"Uncommon",_=>"Rare"});
            option["card_type"]=json!(detail.1.map(|kind|kind.name()));
        }
        _=>{}
    }
}

pub(super) fn relic(relic: &Relic, combat: Option<&Combat>) -> Value {
    let public=crate::encoder::relic_public(relic,combat);
    let mut state=json!({"id":relic.id.name(),"show_counter":public.counter.is_some(),"display_amount":public.counter});
    if !public.vars.is_empty() {
        state["vars"]=public.vars.iter().map(|&(name,value)|(name.to_owned(),json!(value))).collect::<serde_json::Map<_,_>>().into();
    }
    if let Some(status)=public.status {
        state["status"]=json!(status.name().to_ascii_lowercase());
    }
    state
}

#[cfg(test)]
mod tests {
    use super::*;
    use sts2_sim::tables::RelicId;
    #[test]
    fn potion_trade_exports_the_disclosed_type_and_rarity_without_rolling_cards() {
        let mut option=json!({});
        event_offer(Some(NativeEventOffer::Potion(sts2_sim::tables::PotionId::Firepotion)),
            (None,Some(CardType::Skill)),&mut option);
        assert_eq!(option["potion_id"],"FirePotion");
        assert_eq!(option["event_option_key"],"POTION");
        assert_eq!(option["card_rarity"],"Common");
        assert_eq!(option["card_type"],CardType::Skill.name());
    }
    #[test]
    fn wuppy_exports_its_saved_pet_hp_for_the_tooltip() {
        let mut r=Relic::new(RelicId::Wuppy);r.counter=26;r.counter2=60;
        assert_eq!(relic(&r,None),json!({"id":"WUPPY","show_counter":true,"display_amount":26,
            "vars":{"CurrentHp":26,"MaxHp":60},"status":"normal"}));
        r.counter=0;
        assert_eq!(relic(&r,None)["status"],"disabled");
    }
}
