//! Stages a mid-run merchant visit from facts read out of the original game, so a test can compare
//! the native encoder's observation with the advisor's live projection of the very same state.
//! Nothing here is part of a run: it only overwrites the fields a visit exposes to the observation.
use super::*;
use super::screen_fixture::RunFixture;
use super::shop::{SOLD_OUT, ShopCardEntry, ShopPotionEntry, ShopRelicEntry, ShopState};

/// A card slot; `id: None` is a slot whose card was bought (its sale flag survives the purchase).
#[derive(Clone, Debug)]
pub struct MerchantFixtureCard { pub id: Option<CardId>, pub upgraded: bool, pub price: i32, pub on_sale: bool }
/// A relic or potion slot. A bought slot keeps the identity it held, as the simulator's own does.
#[derive(Clone, Copy, Debug)]
pub struct MerchantFixtureOffer<T> { pub id: T, pub price: i32, pub sold: bool }
/// One seat's merchant inventory.
#[derive(Clone, Debug)]
pub struct ShopFixture {
    pub cards: Vec<MerchantFixtureCard>,
    pub colorless: Vec<MerchantFixtureCard>,
    pub relic_offers: Vec<MerchantFixtureOffer<RelicId>>,
    pub potion_offers: Vec<MerchantFixtureOffer<PotionId>>,
    pub removal_cost: i32,
    pub removal_used: bool,
}
#[derive(Clone, Debug)]
pub struct MerchantFixture { pub run: RunFixture, pub shop: ShopFixture }

impl ShopFixture {
    /// The inventory a `character` seat sees; `instance` numbers each offered card.
    pub(in crate::run) fn state(&self, character: Character, mut instance: impl FnMut() -> u32) -> Result<ShopState, String> {
        let mut card_entry = |card: &MerchantFixtureCard, card_type: &'static str| -> Result<ShopCardEntry, String> {
            let Some(id) = card.id else {
                return Ok(ShopCardEntry { card: None, card_type, on_sale: card.on_sale, price: SOLD_OUT });
            };
            Ok(ShopCardEntry { card: Some(Card::from_factory(id, card.upgraded, instance()).ok_or("shop card has no factory")?),
                card_type, on_sale: card.on_sale, price: card.price })
        };
        let mut shop = ShopState { character, ..ShopState::default() };
        // The slot order is the buy index: `cards` then `colorless`, sold slots included.
        for card in &self.cards { shop.cards.try_push(card_entry(card, "Class")?).map_err(|_| "too many class cards")?; }
        for card in &self.colorless { shop.colorless_cards.try_push(card_entry(card, "Colorless")?).map_err(|_| "too many colorless cards")?; }
        for offer in &self.relic_offers {
            shop.relics.try_push(ShopRelicEntry { relic_id: offer.id, rarity: RELIC_INFO[offer.id.index()].rarity,
                price: if offer.sold { SOLD_OUT } else { offer.price } }).map_err(|_| "too many relics")?;
        }
        for offer in &self.potion_offers {
            shop.potions.try_push(ShopPotionEntry { potion_id: offer.id, rarity: POTION_INFO[offer.id.index()].rarity,
                price: if offer.sold { SOLD_OUT } else { offer.price } }).map_err(|_| "too many potions")?;
        }
        shop.removal_cost = self.removal_cost;
        shop.removal_used = self.removal_used;
        Ok(shop)
    }
}

impl RunManager {
    pub fn stage_merchant_fixture(&mut self, fixture: &MerchantFixture) -> Result<(), String> {
        self.stage_run_fixture(&fixture.run, RoomType::Shop)?;
        let character = self.character;
        let ctx = self.run_ctx_mut();
        self.shop = fixture.shop.state(character, || ctx.new_card_id())?;
        self.phase = RunPhase::Shop;
        Ok(())
    }
}
