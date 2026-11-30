//! Starting states of run choices and reward screens, for tests that check the native encoder's
//! legal moves against `RunManager::available_actions`. Each opens the screen through the run's
//! own entry points; nothing here runs in a game.
use super::*;

/// Deck screens with a fixed, variable and single maximum, rest-site Cook and Smith, the shop's
/// card removal, and Orrery's five-reward set.
pub fn native_choice_fixtures() -> Vec<(&'static str, RunManager)> {
    let base = || {
        let mut run = RunManager::new(4100000, RunOptions::default());
        run.unported = None;
        run
    };
    let mut out = Vec::new();
    let mut claws = base();
    claws.begin_run_card_choice("relic:CLAWS", "Choose up to 2 cards to transform", &[0, 1, 2, 3], 0, 2, true,
        RunChoiceEffect::TransformMaul, ChoiceResume::MapChoice);
    out.push(("claws", claws));
    let mut astrolabe = base();
    astrolabe.begin_run_card_choice("relic:ASTROLABE", "Choose 3 cards to transform and upgrade", &[0, 1, 2, 3, 4],
        3, 3, false, RunChoiceEffect::TransformUpgrade, ChoiceResume::MapChoice);
    out.push(("astrolabe", astrolabe));
    let mut remove = base();
    remove.begin_run_card_choice("relic.preserved_fog.pickup", "Choose a card to remove", &[0, 1, 2], 1, 1, false,
        RunChoiceEffect::Remove { damage_after: 0 }, ChoiceResume::MapChoice);
    out.push(("remove_one", remove));
    for (name, relic, option) in [("cook", Some(RelicId::MeatCleaver), "COOK"), ("smith", None, "SMITH")] {
        let mut run = base();
        if let Some(id) = relic { run.run_ctx_mut().relics.push(crate::relic::Relic::new(id)); }
        run.enter_rest_site().expect("rest site");
        let action = run.available_actions().into_iter().find(|a| a.option_id == Some(option)).expect("rest option");
        run.take_action(action).expect("rest option taken");
        out.push((name, run));
    }
    let mut removal = base();
    removal.run_ctx_mut().gold = 1000;
    removal.enter_shop(MapPointType::Shop).expect("shop");
    removal.take_action(RunAction::new(RunActionKind::RemoveCard)).expect("shop removal");
    out.push(("shop_removal", removal));
    let mut orrery = base();
    orrery.run_ctx_mut().room_type = RoomType::Shop;
    orrery.run_ctx_mut().gold = 1000;
    orrery.phase = RunPhase::Shop;
    orrery.shop.relics.push(shop::ShopRelicEntry { relic_id: RelicId::Orrery, rarity: RelicRarity::Shop, price: 175 });
    let buy = orrery.available_actions().into_iter().find(|a| a.kind == RunActionKind::BuyRelic).expect("Orrery offer");
    orrery.take_action(buy).expect("Orrery bought");
    out.push(("orrery", orrery));
    out
}
