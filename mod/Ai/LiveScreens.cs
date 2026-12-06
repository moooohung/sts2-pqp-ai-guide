using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text.Json;
using HarmonyLib;
using MegaCrit.Sts2.Core.CardSelection;
using MegaCrit.Sts2.Core.Context;
using MegaCrit.Sts2.Core.Entities.Cards;
using MegaCrit.Sts2.Core.Entities.Players;
using MegaCrit.Sts2.Core.Entities.RestSite;
using MegaCrit.Sts2.Core.Events;
using MegaCrit.Sts2.Core.Localization;
using MegaCrit.Sts2.Core.Localization.DynamicVars;
using MegaCrit.Sts2.Core.Models;
using MegaCrit.Sts2.Core.Rewards;
using MegaCrit.Sts2.Core.Runs;
using MegaCrit.Sts2.Core.Rooms;
using MegaCrit.Sts2.Core.Entities.Merchant;
using MegaCrit.Sts2.Core.Nodes.Screens.CardSelection;
using MegaCrit.Sts2.Core.Nodes.Screens.Overlays;
using MegaCrit.Sts2.Core.Nodes.Combat;
using MegaCrit.Sts2.Core.Nodes.GodotExtensions;
using MegaCrit.Sts2.Core.TestSupport;

namespace HumanPlayRecorder.Ai;

public static partial class LiveObservation
{
    sealed record SelectionState(CardSelectorPrefs Prefs, string Pile, AbstractModel? Source,
        EnchantmentModel? Enchantment, int Amount, bool SingleCardScreen = false, bool PreviewScreen = false,
        bool Upgrade = false)
    {
        public CardModel[] Selected { get; set; } = [];
        public CardModel[]? Candidates { get; init; }
        public bool? CanCancel { get; init; }
        public bool ManualConfirmation => PreviewScreen || Pile == "Hand" || Prefs.RequireManualConfirmation;
    }
    sealed record RewardLedger(Reward[] Rewards);
    static readonly ConditionalWeakTable<Player, SelectionState> selections = new();
    static readonly ConditionalWeakTable<Player, RewardLedger> rewardLedgers = new();

    internal static void RememberSelection(Player player, CardSelectorPrefs prefs, string pile,
        AbstractModel? source, EnchantmentModel? enchantment = null, int amount = 0)
        => SetSelection(player, new(prefs, pile, source, enchantment, amount));
    internal static void RememberSingleSelection(Player player, bool canSkip, AbstractModel? source)
        => SetSelection(player, new(new CardSelectorPrefs(new LocString("gameplay_ui", "CHOOSE_CARD_HEADER"),
            canSkip ? 0 : 1, 1) { RequireManualConfirmation = false }, "None", source, null, 0, true));
    internal static void RememberDeckSelection(Player player, CardSelectorPrefs prefs,
        AbstractModel? source, EnchantmentModel? enchantment = null, int amount = 0, bool upgrade = false)
        => SetSelection(player, new(prefs, "None", source, enchantment, amount, PreviewScreen: true, Upgrade: upgrade));
    internal static void RememberHandSelection(Player player, CardSelectorPrefs prefs,
        AbstractModel? source, CardModel[] cards)
        => SetSelection(player, new(prefs, "Hand", source, null, 0) { Candidates = cards });
    static void SetSelection(Player player, SelectionState selection)
    {
        selections.Remove(player);
        selections.Add(player, selection);
    }
    internal static void RememberRewards(RewardsSet rewards)
    {
        foreach (var group in rewards.Rewards.GroupBy(reward => reward.Player)) {
            rewardLedgers.Remove(group.Key);
            rewardLedgers.Add(group.Key, new(group.ToArray()));
        }
    }
    internal static void ForgetSelection(Player player) => selections.Remove(player);
    // An AI seat can have several selections open at once, one per unanswered wait. These keep each one as an
    // opaque handle bound to its wait and show the one the seat is answering.
    internal static object? CurrentSelection(Player player) => selections.TryGetValue(player, out var shown) ? shown : null;
    internal static void ShowSelection(Player player, object? selection)
    {
        if (selection is not SelectionState state) selections.Remove(player);
        else if (!selections.TryGetValue(player, out var shown) || !ReferenceEquals(shown, state)) SetSelection(player, state);
    }
    internal static void ForgetOwnSelection(Player player, object? selection)
    {
        if (selections.TryGetValue(player, out var shown) && ReferenceEquals(shown, selection)) selections.Remove(player);
    }
    internal static void RememberSelectedCards(Player player, IEnumerable<CardModel> cards)
    {
        if (!selections.TryGetValue(player, out var selection)) return;
        var current = cards.ToArray();
        if (!selection.Selected.SequenceEqual(current)) RecorderMod.MarkAdvisorDirty();
        selection.Selected = current;
    }
    internal static object? CurrentSelectionScreen() =>
        !TestMode.IsOn && NOverlayStack.Instance?.Peek() is NCardGridSelectionScreen screen ? screen : null;
    // Each selection screen's private state, looked up on the type that declares it, so the start-up self-check sees
    // every name (a lookup on a run-time type would be invisible to it). Its own class: the lookups run, and can fail,
    // only for the screens' readers.
    sealed record ScreenFields(FieldInfo? Prefs, FieldInfo? Selected, FieldInfo? Pile = null, FieldInfo? Close = null,
        FieldInfo? Enchantment = null, FieldInfo? EnchantmentAmount = null);
    static class SelectionScreens
    {
        internal static readonly FieldInfo? Cards = AccessTools.Field(typeof(NCardGridSelectionScreen), "_cards");
        internal static readonly Dictionary<Type, ScreenFields> Declared = new() {
            [typeof(NCombatPileCardSelectScreen)] = new(AccessTools.Field(typeof(NCombatPileCardSelectScreen), "_prefs"),
                AccessTools.Field(typeof(NCombatPileCardSelectScreen), "_selectedCards"),
                Pile: AccessTools.Field(typeof(NCombatPileCardSelectScreen), "_pile")),
            [typeof(NDeckCardSelectScreen)] = new(AccessTools.Field(typeof(NDeckCardSelectScreen), "_prefs"),
                AccessTools.Field(typeof(NDeckCardSelectScreen), "_selectedCards"),
                Close: AccessTools.Field(typeof(NDeckCardSelectScreen), "_closeButton")),
            [typeof(NDeckEnchantSelectScreen)] = new(AccessTools.Field(typeof(NDeckEnchantSelectScreen), "_prefs"),
                AccessTools.Field(typeof(NDeckEnchantSelectScreen), "_selectedCards"),
                Close: AccessTools.Field(typeof(NDeckEnchantSelectScreen), "_closeButton"),
                Enchantment: AccessTools.Field(typeof(NDeckEnchantSelectScreen), "_enchantment"),
                EnchantmentAmount: AccessTools.Field(typeof(NDeckEnchantSelectScreen), "_enchantmentAmount")),
            [typeof(NDeckTransformSelectScreen)] = new(AccessTools.Field(typeof(NDeckTransformSelectScreen), "_prefs"),
                AccessTools.Field(typeof(NDeckTransformSelectScreen), "_selectedCards"),
                Close: AccessTools.Field(typeof(NDeckTransformSelectScreen), "_closeButton")),
            [typeof(NDeckUpgradeSelectScreen)] = new(AccessTools.Field(typeof(NDeckUpgradeSelectScreen), "_prefs"),
                AccessTools.Field(typeof(NDeckUpgradeSelectScreen), "_selectedCards"),
                Close: AccessTools.Field(typeof(NDeckUpgradeSelectScreen), "_closeButton")),
            [typeof(NSimpleCardSelectScreen)] = new(AccessTools.Field(typeof(NSimpleCardSelectScreen), "_prefs"),
                AccessTools.Field(typeof(NSimpleCardSelectScreen), "_selectedCards")),
        };
        internal static readonly ScreenFields Hand = new(AccessTools.Field(typeof(NPlayerHand), "_prefs"),
            AccessTools.Field(typeof(NPlayerHand), "_selectedCards"));
        internal static ScreenFields? Of(Type type)
        {
            for (var current = type; current is not null; current = current.BaseType)
                if (Declared.TryGetValue(current, out var fields)) return fields;
            return null;
        }
    }
    /// <summary>The cards selected so far on one of the game's card selection screens, or null.</summary>
    internal static IEnumerable<CardModel>? SelectedOnScreen(object screen) =>
        SelectionScreens.Of(screen.GetType())?.Selected?.GetValue(screen) as IEnumerable<CardModel>;

    internal static IReadOnlyList<CardModel>? ReadSelectionScreen(Player player, object screen)
    {
        FrameCaptureBudget.Check();
        var cards = SelectionScreens.Cards?.GetValue(screen) as IReadOnlyList<CardModel>;
        if (cards is not { Count: > 0 } || !ReferenceEquals(cards[0].Owner, player)) return null;
        var fields = SelectionScreens.Of(screen.GetType());
        if (fields?.Prefs?.GetValue(screen) is not CardSelectorPrefs prefs ||
            fields.Selected?.GetValue(screen) is not IEnumerable<CardModel> selected)
            throw new AdviceUnavailableException(AdviceReason.StateNotExposed, "추천 불가: 게임이 이 선택 화면의 현재 선택 상태를 공개하지 않았습니다.");
        selections.TryGetValue(player, out var previous);
        var source = previous is not null && previous.Prefs.Equals(prefs) ? previous.Source : null;
        var enchantment = fields.Enchantment?.GetValue(screen) as EnchantmentModel;
        int amount = fields.EnchantmentAmount?.GetValue(screen) is int value ? value : 0;
        string pile = fields.Pile?.GetValue(screen) is MegaCrit.Sts2.Core.Entities.Cards.CardPile livePile
            ? livePile.Type.ToString() : "None";
        bool preview = screen is NDeckCardSelectScreen or NDeckEnchantSelectScreen or
            NDeckUpgradeSelectScreen or NDeckTransformSelectScreen;
        bool? canCancel = fields.Close?.GetValue(screen) is NButton close ? close.IsEnabled : null;
        SetSelection(player, new(prefs, pile, source, enchantment, amount, PreviewScreen: preview,
            Upgrade: screen is NDeckUpgradeSelectScreen) {
            Selected = previous?.Selected ?? [], CanCancel = canCancel
        });
        RememberSelectedCards(player, selected);
        return cards;
    }
    internal static IReadOnlyList<CardModel>? ReadHandSelection(Player player, object hand)
    {
        if (!selections.TryGetValue(player, out var previous) || previous.Pile != "Hand" ||
            previous.Candidates is not { } cards)
            throw new AdviceUnavailableException(AdviceReason.StateNotExposed, "추천 불가: 게임이 현재 손패 선택의 후보 목록을 공개하지 않았습니다.");
        if (SelectionScreens.Hand.Prefs?.GetValue(hand) is not CardSelectorPrefs prefs ||
            SelectionScreens.Hand.Selected?.GetValue(hand) is not IEnumerable<CardModel> selected)
            throw new AdviceUnavailableException(AdviceReason.StateNotExposed, "추천 불가: 게임이 현재 손패 선택 상태를 공개하지 않았습니다.");
        SetSelection(player, previous with { Prefs = prefs });
        RememberSelectedCards(player, selected);
        return cards;
    }
    internal static IReadOnlyList<AiAdvisor.LiveOption>? CurrentSelectionOptions(RunState run, Player player)
    {
        RecorderMod.CheckUnsupportedChoice(player);
        IReadOnlyList<CardModel>? cards = null;
        if (CurrentSelectionScreen() is { } screen) cards = ReadSelectionScreen(player, screen);
        else if (!TestMode.IsOn && LocalContext.IsMe(player) && NPlayerHand.Instance is { IsInCardSelection: true } hand)
            cards = ReadHandSelection(player, hand);
        return cards is null ? null : SelectionOptions(run.GetPlayerSlotIndex(player), player, cards);
    }
    internal static IReadOnlyList<AiAdvisor.LiveOption> SelectionOptions(int seat, Player player, IReadOnlyList<CardModel> cards)
    {
        if (!selections.TryGetValue(player, out var selection))
            return GameOptionAdapters.Cards(seat, cards, false);
        if (selection.SingleCardScreen)
            return GameOptionAdapters.Cards(seat, cards, selection.Prefs.MinSelect == 0);
        // The multiplayer shop's removal is one pick of a card offer (encoder/multiplayer.rs MpPhase::Shop while
        // removing): its manual-confirmation preview has no native counterpart, so nothing is advised there.
        if (ShopRemoval(player) && selection.Selected.Length > 0) return [];
        var result = GameOptionAdapters.Cards(seat, cards, false).Where(option =>
            selection.Selected.Contains((CardModel)option.Option) ||
            selection.Selected.Length < selection.Prefs.MaxSelect).ToList();
        bool cancel = selection.Prefs.Cancelable && selection.CanCancel != false;
        if (cancel)
            result.Add(new(AiAdvisor.Options.Skip, JsonSerializer.Serialize(new RecordedAction("Choose", seat,
                indices: [], cards: []), RecordingFormat.Json), AiAdvisor.DecisionAction.Confirm));
        if ((selection.ManualConfirmation || selection.Prefs.MinSelect == 0) &&
            selection.Selected.Length >= selection.Prefs.MinSelect && (selection.Selected.Length > 0 || !cancel)) {
            var indices = selection.Selected.Select(card => Array.IndexOf(cards.ToArray(), card)).ToArray();
            result.Add(new(AiAdvisor.Options.Confirm, JsonSerializer.Serialize(new RecordedAction("ConfirmChoice", seat,
                indices: indices, cards: selection.Selected.Select(card => new CardRef(card.Id.Entry, card.CurrentUpgradeLevel)).ToArray()),
                RecordingFormat.Json), AiAdvisor.DecisionAction.Confirm));
        }
        return result;
    }
    // MerchantCardRemovalEntry.DoCardRemoval's deck choice in a multiplayer shop: FromDeckForRemoval with the
    // removal prompt and no source model (a bought relic's or potion's choice names its model).
    static bool ShopRemoval(Player player) =>
        player.RunState.Players.Count > 1 && player.RunState.CurrentRoom is MerchantRoom &&
        selections.TryGetValue(player, out var selection) && selection.Source is null &&
        selection.Prefs.Prompt is { } prompt && CardSelectorPrefs.RemoveSelectionPrompt is var removal &&
        prompt.LocTable == removal.LocTable && prompt.LocEntryKey == removal.LocEntryKey;
    internal static object ConfirmationOption(Player player) =>
        selections.TryGetValue(player, out var selection) && selection.Prefs.MinSelect == 0 &&
        selection.Prefs.Cancelable && selection.CanCancel != false && selection.Selected.Length == 0
            ? AiAdvisor.Options.Skip : AiAdvisor.Options.Confirm;
    sealed class ScreenRows
    {
        public int FocusedReward;
        public int Choice;
        public readonly Dictionary<object, int> Targets = new(ReferenceEqualityComparer.Instance);
        public readonly Dictionary<object, Id?> Models = new(ReferenceEqualityComparer.Instance);
        public readonly Dictionary<object, int> Parameters = new(ReferenceEqualityComparer.Instance);
        // A candidate's gold cost where it is not the recorded input's price (null: none).
        public readonly Dictionary<object, int?> GoldCosts = new(ReferenceEqualityComparer.Instance);
        // A candidate's amount (Mend's heal on its target).
        public readonly Dictionary<object, int> Amounts = new(ReferenceEqualityComparer.Instance);
        // An option's action names enter only through Action (live-vocabulary-test resolves its call sites).
        readonly Dictionary<object, string> actions = new(ReferenceEqualityComparer.Instance);
        public void Action(object option, string action) => actions[option] = action;
        public string ActionFor(object option, string recorded) => actions.GetValueOrDefault(option, recorded);
    }
    static string EventKey(string key) =>
        key.Replace(".pages.", ".", StringComparison.Ordinal).Replace(".options.", ".", StringComparison.Ordinal);

    // The simulator's combat Resolver.step for each selector source (sim content/potions.rs,
    // cards_silent.rs, cards_regent.rs, flow.rs); every other combat selector resolves at step 0.
    static int ResolverStage(AbstractModel? source) => source switch {
        MegaCrit.Sts2.Core.Models.Potions.Ashwater or MegaCrit.Sts2.Core.Models.Powers.StratagemPower
            or MegaCrit.Sts2.Core.Models.Powers.ToolsOfTheTradePower
            or MegaCrit.Sts2.Core.Models.Powers.ForegoneConclusionPower
            or MegaCrit.Sts2.Core.Models.Powers.TyrannyPower => 1,
        MegaCrit.Sts2.Core.Models.Potions.GamblersBrew => 2,
        MegaCrit.Sts2.Core.Models.Potions.TouchOfInsanity => 3,
        MegaCrit.Sts2.Core.Models.Potions.DropletOfPrecognition => 4,
        MegaCrit.Sts2.Core.Models.Potions.LiquidMemories => 5,
        _ => 0
    };
    static void SelectionRows(Snapshot snapshot, Player player, int owner,
        IReadOnlyList<AiAdvisor.LiveOption> options, Dictionary<object, int> handles, ScreenRows screen, bool combat)
    {
        if (CurrentSelectionScreen() is { } current) ReadSelectionScreen(player, current);
        if (!selections.TryGetValue(player, out var selection)) {
            if (FrameCaptureBudget.Active)
                throw new AdviceUnavailableException(AdviceReason.StateNotExposed, "추천 불가: 이 선택 화면의 목적과 선택 범위가 게임 컨텍스트에 없습니다.");
            return;
        }
        bool multi = player.RunState.Players.Count > 1;
        // Hefty Tablet is a native CardReward, not a RunChoice (sim run/manager.rs and encoder/solo.rs solo_rewards).
        if (!combat && !multi && selection.Source is RelicModel { Id.Entry: "HEFTY_TABLET" }) {
            int reward = snapshot.Add(new Element("Reward") { owner = owner, detail = [I("RewardKind", "Card")] }
                .N("reward_order", 0).N("remaining_rerolls", 0).N("remaining_sacrifices", 0)
                .F("Selected", true).F("Skippable", true).F("SkipCompletes", true));
            screen.FocusedReward = reward;
            foreach (var option in options) {
                if (option.Option is not CardModel card) continue;
                handles[card] = Card(snapshot, card, owner, reward, "None", null);
                screen.Action(card, "PickCard");
            }
            if (options.Any(option => ReferenceEquals(option.Option, AiAdvisor.Options.Skip))) {
                handles[AiAdvisor.Options.Skip] = reward;
                screen.Action(AiAdvisor.Options.Skip, "Skip");
            }
            return;
        }
        // The rest site's Smith deck choice (encoder/solo.rs choice, multiplayer.rs mp_rest): its own purpose, no
        // effect, and every option's upgrade preview.
        bool smith = !combat && selection.Upgrade && player.RunState.CurrentRoom is RestSiteRoom;
        string? effect, purpose;
        if (combat) {
            // A combat selection names its source kind (sim choice.rs ChoiceSrc) and no effect.
            purpose = selection.Enchantment is not null ? "RunChoiceEffectEnchant" : selection.Source switch {
                CardModel => "ChoiceSrcCard", RelicModel => "ChoiceSrcRelic", PotionModel => "ChoiceSrcPotion", _ => null
            };
            effect = null;
        }
        else if (smith) {
            purpose = multi ? "NativeModalKindSmith" : "RunDeckChoiceKindSmith";
            effect = null;
        }
        else (purpose, effect) = RunChoicePurpose(player, selection, options, multi);
        var prefs = selection.Prefs;
        bool sourcelessNeowLeadPaperweight = multi && selection.Source is RelicModel { Id.Entry: "LEAD_PAPERWEIGHT" };
        var row = new Element("Choice") {
            // Outside combat the native solo choice names no source model (encoder/solo.rs choice row).
            owner = owner, model = (combat || multi) && !sourcelessNeowLeadPaperweight && selection.Source is { } sourceModel
                ? Model(sourceModel) : null,
            detail = combat ? [purpose is null ? null : I("ChoicePurpose", purpose), null, I("PileKind", selection.Pile)]
                : [purpose is null ? null : I("ChoicePurpose", purpose), effect is null || smith ? null : I("EffectId", effect)]
        }.N("minimum", prefs.MinSelect).N("maximum", prefs.MaxSelect).N("selected_count", selection.Selected.Length)
            .N("owner_seat", snapshot.seat)
            .F("Optional", prefs.MinSelect == 0 || prefs.Cancelable)
            // The training encoder marks one-card hand picks single even though the hand UI confirms them.
            .F("SingleSelect", prefs.MaxSelect == 1 && (selection.Pile == "Hand" || !selection.ManualConfirmation))
            .F("Ordered", !combat || selection.Pile == "Hand")
            .F("CanConfirm", selection.Selected.Length >= prefs.MinSelect);
        if (combat) row.N("resolver_stage", ResolverStage(selection.Source));
        // The solo rest site's deck choice is a one-card pick with no confirm or cancel (native RunDeckChoiceKind
        // bounds (1, 1, not optional, single)).
        if (smith && player.RunState.Players.Count == 1)
            row.F("Optional", false).F("SingleSelect", true).F("CanConfirm", false);
        int parent = snapshot.Add(row);
        screen.Choice = parent;
        screen.Action(AiAdvisor.Options.Confirm, "ConfirmChoice");
        if (options.Any(option => ReferenceEquals(option.Option, AiAdvisor.Options.Skip))) {
            handles[AiAdvisor.Options.Skip] = parent;
            screen.Action(AiAdvisor.Options.Skip, "ConfirmChoice");
        }
        if (selection.Enchantment is { } enchantment)
            snapshot.Add(new Element("Modifier") { owner = owner, parent = parent,
                model = I("EnchantmentId", enchantment.Id.Entry) }.N("amount", selection.Amount));
        foreach (var (option, index) in options.Select((option, index) => (option, index))) {
            if (option.Option is not CardModel card) continue;
            int source = combat && selection.Pile != "Hand"
                ? Card(snapshot, card, owner, parent, selection.Pile, null)
                : handles.TryGetValue(card, out int existing) ? existing : Card(snapshot, card, owner, parent, "None", null);
            handles[card] = source;
            int selectedAt = Array.IndexOf(selection.Selected, card);
            var choiceRow = new Element("ChoiceOption") {
                owner = owner, parent = parent, model = Model(card)
            }.N("offer_order", index).F("Selected", selectedAt >= 0);
            if (selectedAt >= 0) choiceRow.N("selected_order", selectedAt).N("retrieval_order", selectedAt);
            int target = snapshot.Add(choiceRow);
            snapshot.Edge(target, source, "Source");
            screen.Targets[card] = target;
            if (smith && UpgradePreviews.Usable) UpgradePreview(snapshot, card, source, target, owner, purpose!);
        }
    }
    // An out-of-combat selection's purpose and effect as the native encoder names them. Solo: the pending
    // RunChoiceEffect (sim run/native_view.rs NativeRunChoice purpose/effect; each relic's own effect at its
    // begin_run_card_choice / offer_card_grid site). Multiplayer: the pickup's modal kind (encoder/multiplayer.rs
    // mp_pickup, mp_merchant_pickup), with no effect. A relic, card or potion source the simulator gives no
    // choice is refused rather than sent under a name the policy never saw.
    static (string? Purpose, string? Effect) RunChoicePurpose(Player player, SelectionState selection,
        IReadOnlyList<AiAdvisor.LiveOption> options, bool multi)
    {
        if (!multi && selection.Enchantment is not null) return ("RunChoiceEffectEnchant", "RunChoiceEffectEnchant");
        switch (selection.Source) {
            case EventModel:
                // An event's grid of generated cards to keep (RoomFullOfCheese's Gorge: CardSelectCmd.FromSimpleGrid
                // over new cards) is the native RunChoiceEffect AddCards.
                return !multi && selection.Pile == "None" && !selection.PreviewScreen &&
                    options.Any(o => o.Option is CardModel card && !player.Deck.Cards.Contains(card))
                    ? ("RunChoiceEffectAddCards", "RunChoiceEffectAddCards") : (null, null);
            case RelicModel relic when multi:
                if (player.RunState.CurrentRoom is MerchantRoom) return ("ChoiceSrcRelic", null);
                return relic.Id.Entry switch {
                    "LEAD_PAPERWEIGHT" or "HEFTY_TABLET" or "MASSIVE_SCROLL" => ("NativeModalKindNeowCardReward", null),
                    "POMANDER" => ("NativeModalKindPomander", null),
                    "PRECISE_SCISSORS" => ("NativeModalKindPreciseScissors", null),
                    "NEW_LEAF" => ("NativeModalKindNewLeaf", null),
                    "PAELS_GROWTH" => ("NativeModalKindPaelsGrowth", null),
                    "PRECARIOUS_SHEARS" => ("NativeModalKindPrecariousShears", null),
                    _ => throw new AdviceUnavailableException(AdviceReason.UnsupportedScreen, "LIVE_CHOICE_PURPOSE_UNKNOWN:" + relic.Id.Entry)
                };
            case RelicModel relic:
                return relic.Id.Entry switch {
                    "LEAD_PAPERWEIGHT" or "SEA_GLASS" => ("RunChoiceEffectAddCards", "RunChoiceEffectAddCards"),
                    "ASTROLABE" => ("RunChoiceEffectTransformUpgrade", "RunChoiceEffectTransformUpgrade"),
                    "CLAWS" => ("RunChoiceEffectTransformMaul", "RunChoiceEffectTransformMaul"),
                    "NEW_LEAF" => ("RunChoiceEffectTransform", "RunChoiceEffectTransform"),
                    "EMPTY_CAGE" or "PRECISE_SCISSORS" or "PRECARIOUS_SHEARS" or "BIIIG_HUG" =>
                        ("RunChoiceEffectRemove", "RunChoiceEffectRemove"),
                    "PRESERVED_FOG" => ("RunChoiceEffectRemoveAndAddCard", "RunChoiceEffectRemoveAndAddCard"),
                    "POMANDER" or "YUMMY_COOKIE" => ("RunChoiceEffectUpgrade", "RunChoiceEffectUpgrade"),
                    "DOLLYS_MIRROR" => ("RunChoiceEffectDuplicate", "RunChoiceEffectDuplicate"),
                    "PAELS_TOOTH" => ("RunChoiceEffectStorePaelsTooth", "RunChoiceEffectStorePaelsTooth"),
                    _ => throw new AdviceUnavailableException(AdviceReason.UnsupportedScreen, "LIVE_CHOICE_PURPOSE_UNKNOWN:" + relic.Id.Entry)
                };
            case CardModel:
                return ("ChoiceSrcCard", null);
            case PotionModel:
                return ("ChoiceSrcPotion", null);
            default:
                return (null, null);
        }
    }
    static void EventRows(Snapshot snapshot, RunState run, int seat, int owner,
        IReadOnlyList<AiAdvisor.LiveOption> options, Dictionary<object, int> handles, ScreenRows screen)
    {
        var model = RunManager.Instance.EventSynchronizer.GetEventForPlayer(run.Players[seat]);
        LiveModelData.Item(model, "Event", () => {
            EventContentRows(snapshot, model, run, owner, options, handles, screen);
            return true;
        });
    }
    static void EventContentRows(Snapshot snapshot, EventModel model, RunState run, int owner,
        IReadOnlyList<AiAdvisor.LiveOption> options, Dictionary<object, int> handles, ScreenRows screen)
    {
        var eventId = I("EventId", model.Id.Entry);
        int parent = snapshot.Add(new Element("Event") { owner = owner, model = eventId, detail = [eventId] });
        string pageKey = (model.Description ?? model.InitialDescription).LocEntryKey;
        if (pageKey.EndsWith(".description", StringComparison.Ordinal)) pageKey = pageKey[..^".description".Length];
        var pageId = I("EventPageId", EventKey(pageKey));
        int page = snapshot.Add(new Element("EventPage") { owner = owner, parent = parent, model = pageId, detail = [pageId] });
        foreach (var (option, index) in options.Select((option, index) => (option, index))) {
            FrameCaptureBudget.Check();
            if (option.Option is not EventOption offer) continue;
            LiveModelData.Item(model, "EventOption." + offer.TextKey, () => {
            var input = option.Input;
            int order = input.index ?? index;
            bool neow = model.Id.Entry == "NEOW" && offer.Relic is not null;
            var id = neow ? I("EventOptionId", "NeowPageNameRelicIdEntry") : Model(offer);
            var row = new Element("EventOption") {
                owner = owner, parent = page, model = offer.Relic is { } relic ? Model(relic) : id, detail = [id]
            }.N("option_order", order).F("Locked", offer.IsLocked);
            if (neow) row.N("parameter", order);
            var parameters = neow || model.Id.Entry == "SELF_HELP_BOOK" ? null
                : EventParameters(model, offer, model.Owner!, run.Players.Count);
            if (parameters is not null) EventDescription(row, parameters);
            int handle = snapshot.Add(row);
            handles[offer] = handle;
            screen.Models[offer] = neow && run.Players.Count > 1 ? Model(offer.Relic!) : id;
            if (neow && run.Players.Count > 1) screen.Action(offer, "ChooseNeow");
            if (neow && run.Players.Count == 1) screen.Parameters[offer] = order;
            if (parameters is not null) EventParameterRows(snapshot, parameters, owner, handle);
            else if (offer.Relic is not null)
                snapshot.Add(new Element("EffectParameter") { owner = owner, parent = handle,
                    model = I("PublicVariable", "RelicsGain"),
                    detail = [I("EffectId", "EventEffectAddRelic"), I("PublicEventTiming", "Immediate")]
                }.N("amount", 1));
            if (offer.Relic is { } offered) Relic(snapshot, offered, owner, handle);
            if (model.Id.Entry == "SELF_HELP_BOOK") {
                var enchantment = offer.TextKey switch {
                    "SELF_HELP_BOOK.pages.INITIAL.options.READ_THE_BACK" => ("Sharp", "Enchantment1Amount"),
                    "SELF_HELP_BOOK.pages.INITIAL.options.READ_PASSAGE" => ("Nimble", "Enchantment2Amount"),
                    "SELF_HELP_BOOK.pages.INITIAL.options.READ_ENTIRE_BOOK" => ("Swift", "Enchantment3Amount"),
                    _ => default
                };
                if (enchantment.Item1 is not null)
                    foreach (var (name, amount) in new[] {
                        ("CardsEnchant", 1), ("EnchantmentAmount", decimal.ToInt32(model.DynamicVars[enchantment.Item2].BaseValue))
                    })
                        snapshot.Add(new Element("EffectParameter") { owner = owner, parent = handle,
                            model = I("PublicVariable", name),
                            detail = [null, I("PublicEventTiming", "Immediate"), I("EnchantmentId", enchantment.Item1)]
                        }.N("amount", amount));
            }
            return true;
            });
        }
    }
    static void RewardRows(Snapshot snapshot, Player player, int owner,
        IReadOnlyList<AiAdvisor.LiveOption> options, Dictionary<object, int> handles, ScreenRows screen)
    {
        // The open card reward, or the rewards screen itself (encoder/solo.rs solo_rewards): every unclaimed reward
        // of the screen in order, each the source of its own pick.
        var focused = options.Select(option => option.Reward).OfType<CardReward>().FirstOrDefault();
        Reward[] rewards;
        if (focused is not null)
            rewards = rewardLedgers.TryGetValue(player, out var ledger) && ledger.Rewards.Contains(focused)
                ? ledger.Rewards.Where(reward => !reward.SuccessfullySelected).ToArray() : [focused];
        else if (player.RunState.Players.Count == 1 && rewardLedgers.TryGetValue(player, out var screenLedger) && options.Any(option =>
                     option.Option is Reward or RelicModel or PotionModel or CardModel && option.Input.reward_index is not null))
            rewards = screenLedger.Rewards.Where(reward => !reward.SuccessfullySelected).ToArray();
        else return;
        int display = 0;
        foreach (var reward in rewards) {
            string? kind = reward switch {
                CardReward => "Card", PotionReward => "Potion", RelicReward => "Relic", GoldReward => "Gold",
                SpecialCardReward => "SpecialCard", CardRemovalReward => "RemoveCard", _ => null
            };
            if (kind is null) continue;
            bool active = ReferenceEquals(reward, focused);
            var row = new Element("Reward") { owner = owner, detail = [I("RewardKind", kind)] }
                .N("reward_order", display++).F("Selected", active)
                .F("Skippable", reward is not CardReward cards || cards.CanSkip)
                .F("SkipCompletes", reward is not CardReward);
            if (reward is CardReward cardReward)
                row.N("remaining_rerolls", cardReward.CanReroll && player.Relics.Any(r => r.Id.Entry == "DRIFTWOOD" && r.Status.ToString() != "Disabled") ? 1 : 0)
                    // Pael's Wing adds SACRIFICE to every card reward, Driftwood or not (PaelsWing.cs:73-81).
                    .N("remaining_sacrifices", GameOptionAdapters.CanSacrifice(cardReward) ? 1 : 0);
            if (reward is GoldReward gold) row.N("amount", gold.Amount);
            int parent = snapshot.Add(row);
            // On the rewards screen each pick acts on its reward row.
            if (focused is null) handles[reward] = parent;
            if (reward is PotionReward { Potion: { } potion }) {
                Potion(snapshot, potion, owner, parent, 0, player.PotionSlots.Count);
                if (focused is null) handles[potion] = parent;
            }
            if (reward is RelicReward { Relic: { } relic }) {
                snapshot.Add(new Element("Modifier") { owner = owner, parent = parent, model = Model(relic) }.N("amount", 1));
                Relic(snapshot, relic, owner, parent);
                if (focused is null) handles[relic] = parent;
            }
            // The special card is its pick's source (encoder/solo.rs NativeRewardContent::SpecialCard).
            if (reward is SpecialCardReward special && GameOptionAdapters.SpecialCard(special) is { } specialCard) {
                int cardRow = Card(snapshot, specialCard, owner, parent, "None", null);
                if (focused is null) handles[specialCard] = cardRow;
            }
            if (!active) continue;
            screen.FocusedReward = parent;
            foreach (var card in focused.Cards)
                handles[card] = Card(snapshot, card, owner, parent, "None", null);
        }
    }
    // The game empties a relic or potion slot once it is bought (MerchantRelicEntry and MerchantPotionEntry
    // ClearAfterPurchase set Model = null), but the simulator's sold slot keeps naming the item it held and the
    // policy was trained on that offer row. What the game still lists is this visit's purchases
    // (PlayerMapPointHistoryEntry.BoughtRelics / BoughtPotions), in purchase order rather than slot order, and a
    // slot seen while stocked is remembered by slot. A sold slot is named only when those say which item it held.
    static readonly ConditionalWeakTable<MerchantEntry, ModelId> heldOffers = new();

    // Each slot's item, `Known` being a stocked slot's own or a sold slot's remembered one. A sold slot nobody
    // remembers is named by the purchases left over once the remembered ones are taken out, which is only
    // certain when they are all one item (a single such slot included); a restocked slot buys more than it
    // leaves sold, so any other count is ambiguous too.
    internal static ModelId[] SlotIdentities(IReadOnlyList<(bool Sold, ModelId? Known)> slots, IReadOnlyList<ModelId> bought)
    {
        int unnamed = slots.Count(slot => slot.Sold && slot.Known is null);
        var left = bought.ToList();
        foreach (var slot in slots)
            if (slot.Sold && slot.Known is { } remembered) left.Remove(remembered);
        if (unnamed > 0 && (left.Count != unnamed || left.Distinct().Count() != 1))
            throw new AdviceUnavailableException(AdviceReason.StateNotExposed, SoldOfferUnavailable);
        return slots.Select(slot => slot.Known ?? left[0]).ToArray();
    }
    // The one approved reason for a shop whose list cannot be taken yet; a shop whose sold relic or potion cannot be
    // named is refused with it too, so the badge's tooltip never shows wording that was not approved.
    internal const string ShopListUnavailable = "추천 불가: 해당 플레이어의 상점 목록을 동기화하는 중입니다.";
    internal const string SoldOfferUnavailable = ShopListUnavailable;

    static AbstractModel[] Offered<TEntry, TModel>(IReadOnlyList<TEntry> entries, Func<TEntry, TModel?> stocked,
        IReadOnlyList<ModelId> bought) where TEntry : MerchantEntry where TModel : AbstractModel
    {
        foreach (var entry in entries)
            if (stocked(entry) is { } model) heldOffers.AddOrUpdate(entry, model.Id);
        var ids = SlotIdentities([.. entries.Select(entry =>
            (Sold: !entry.IsStocked, Known: heldOffers.TryGetValue(entry, out var held) ? held : null))], bought);
        return [.. entries.Select((entry, index) => (AbstractModel)(stocked(entry) ?? ModelDb.GetById<TModel>(ids[index])))];
    }
    // The rest site (encoder/solo.rs RunPhase::RestSite, multiplayer.rs mp_rest): every option of the seat's site in
    // order, locked ones included, with its heal and public parameters, and for Smith the upgrade preview of each
    // deck card; the services stay listed while a choice they opened is on screen.
    static void RestRows(Snapshot snapshot, RunState run, int seat, int owner,
        Dictionary<object, int> handles, ScreenRows screen)
    {
        var player = run.Players[seat];
        bool multi = run.Players.Count > 1;
        foreach (var (rest, index) in RunManager.Instance.RestSiteSynchronizer.GetOptionsForPlayer(player)
                     .Select((rest, index) => (rest, index))) {
            FrameCaptureBudget.Check();
            var row = new Element("RestService") { owner = owner, detail = [I("RestOptionKind", rest.OptionId)] }
                .N("service_order", index).F("Locked", !rest.IsEnabled);
            // The HP the rest actually restores: CreatureCmd.Heal clamps GetHealAmount at the missing HP.
            int heal = Math.Min((int)HealRestSiteOption.GetHealAmount(player),
                Math.Max(0, player.Creature.MaxHp - player.Creature.CurrentHp));
            if (rest is HealRestSiteOption) row.N("amount", heal);
            int service = snapshot.Add(row);
            handles[rest] = service;
            screen.Targets[rest] = owner;
            void Parameter(string name, int amount) => snapshot.Add(new Element("EffectParameter") {
                owner = owner, parent = service, model = I("PublicVariable", name) }.N("amount", amount));
            RelicModel? Owned(string id) => player.Relics.FirstOrDefault(r => r.Id.Entry == id);
            switch (rest) {
                case HealRestSiteOption:
                    Parameter("Heal", heal);
                    if (Owned("STONE_HUMIDIFIER") is not null) Parameter("MaxHpGain", 5);
                    if (Owned("TINY_MAILBOX") is not null) Parameter("PotionsGain", 2);
                    if (Owned("DREAM_CATCHER") is { } catcher && catcher.Status.ToString() != "Disabled") Parameter("CardsGain", 1);
                    break;
                case SmithRestSiteOption: Parameter("CardsUpgrade", 1); break;
                case DigRestSiteOption or HatchRestSiteOption: Parameter("RelicsGain", 1); break;
                case LiftRestSiteOption:
                    Parameter("StrengthGain", 1);
                    if (Owned("GIRYA") is MegaCrit.Sts2.Core.Models.Relics.Girya girya)
                        Parameter("LiftsLeft", Math.Max(0, 3 - girya.TimesLifted));
                    break;
                case CookRestSiteOption:
                    Parameter("CardsRemove", CookAmount("_cardsToRemove"));
                    Parameter("MaxHpGain", CookAmount("_maxHpGain"));
                    break;
                case CloneRestSiteOption:
                    Parameter("CardsDuplicate", player.Deck.Cards.Count(c => c.Enchantment?.Id.Entry == "CLONE")); break;
                case KindleRestSiteOption: Parameter("Combats", 5); break;
                case EvolveRestSiteOption:
                    Parameter("RelicsGain", 1);
                    Parameter("CardsTransform", player.Deck.Cards.Count(c => c.Id.Entry == "BYRD_SWOOP"));
                    break;
                case RestoreRestSiteOption:
                    if (Owned("WUPPY") is MegaCrit.Sts2.Core.Models.Relics.Wuppy wuppy) Parameter("CurrentHp", wuppy.MaxHp);
                    break;
            }
            if (rest is SmithRestSiteOption)
                foreach (var card in player.Deck.Cards)
                    if (UpgradePreviews.Usable && handles.TryGetValue(card, out int deckCard))
                        UpgradePreview(snapshot, card, deckCard, service, owner, multi ? "NativeModalKindSmith" : "RunDeckChoiceKindSmith");
        }
    }
    // CookRestSiteOption's own constants: the numbers its Description shows and OnSelect removes and grants
    // (a locked Cook's description carries no numbers, the native row lists them either way).
    internal static int CookAmount([GameMember(MemberTypes.Field, Type = typeof(CookRestSiteOption))] string constant) =>
        Convert.ToInt32(AccessTools.Field(typeof(CookRestSiteOption), constant).GetRawConstantValue());
    // NUpgradePreview's card: a clone of the card upgraded once, outside the run's card scope (encoder/v2.rs
    // upgrade_preview); a card that cannot be upgraded has none.
    static void UpgradePreview(Snapshot snapshot, CardModel card, int source, int parent, int owner, string purpose)
    {
        if (!card.IsUpgradable) return;
        var upgraded = UpgradePreviews.Upgraded(card);
        int marker = snapshot.Add(new Element("UpgradePreview") { owner = owner, parent = parent, model = Model(card),
            detail = [I("ChoicePurpose", purpose)] });
        snapshot.Edge(marker, source, "Source");
        snapshot.Edge(marker, Card(snapshot, upgraded, owner, marker, "None", null), "Target");
    }
    static void ScreenState(Snapshot snapshot, RunState run, int seat, int owner,
        IReadOnlyList<AiAdvisor.LiveOption> options, Dictionary<object, int> handles, ScreenRows screen, bool combat)
    {
        if (!combat && run.CurrentRoom is RestSiteRoom) RestRows(snapshot, run, seat, owner, handles, screen);
        // Mend's target pick (encoder/multiplayer.rs mp_rest): a NativeModalKindMend choice of one, optional, each
        // healable seat a Choose targeting its seat with the heal it would get, and the cancel a Skip on the choice.
        if (!combat && options.Any(option => option.Option is GameOptionAdapters.MendTarget)) {
            int choice = snapshot.Add(new Element("Choice") { owner = owner, detail = [I("ChoicePurpose", "NativeModalKindMend")] }
                .N("minimum", 1).N("maximum", 1).N("selected_count", 0).N("owner_seat", snapshot.seat)
                .F("Optional", true).F("SingleSelect", true).F("Ordered", true).F("CanConfirm", false));
            foreach (var option in options) {
                handles[option.Option] = choice;
                screen.Models[option.Option] = null;
                if (option.Option is GameOptionAdapters.MendTarget mend) {
                    screen.Targets[mend] = handles[mend.Player];
                    screen.Amounts[mend] = (int)MendRestSiteOption.GetHealAmount(mend.Player);
                    screen.Action(mend, "Choose");
                } else screen.Action(option.Option, "Skip");
            }
            return;
        }
        bool removing = !combat && ShopRemoval(run.Players[seat]);
        if (!removing && options.Any(option => option.Input.kind is "Choose" or "ConfirmChoice")) {
            if (!combat) SelectionRows(snapshot, run.Players[seat], owner, options, handles, screen, false);
            return;
        }
        if (options.Any(option => option.Option is IReadOnlyList<CardModel>)) {
            int parent = run.Players.Count == 1
                ? snapshot.Add(new Element("Reward") { owner = owner, detail = [I("RewardKind", "CardBundles")] }
                    .N("reward_order", 0).F("Selected", true).F("Skippable", false).F("SkipCompletes", true)) : 0;
            foreach (var (option, index) in options.Select((option, index) => (option, index)))
                if (option.Option is IReadOnlyList<CardModel> bundle)
                    handles[bundle] = Bundle(snapshot, bundle, owner, parent, index, run.Players.Count > 1);
        } else if (options.Any(option => option.Reward is CardReward))
            RewardRows(snapshot, run.Players[seat], owner, options, handles, screen);
        else if (run.CurrentRoom is MerchantRoom merchant) {
            var inventory = GameOptionAdapters.ShopInventory(run.Players[seat]);
            void Offer(MerchantEntry entry, int index, object source)
            {
                FrameCaptureBudget.Check();
                var row = new Element("Offer") { owner = owner, model = Model(source) }
                    .N("offer_order", index).F("Sold", !entry.IsStocked)
                    .F("OnSale", entry is MerchantCardEntry { IsOnSale: true });
                if (entry.IsStocked) row.N("price", entry.Cost);
                int parent = snapshot.Add(row);
                handles[source] = parent;
                if (source is CardModel card) {
                    int child = Card(snapshot, card, owner, parent, "None", null);
                    snapshot.Edge(parent, child, "Member");
                    screen.Targets[card] = child;
                } else if (source is RelicModel relic) Relic(snapshot, relic, owner, parent);
                else if (source is PotionModel potion) Potion(snapshot, potion, owner, parent, 0, 0);
            }
            foreach (var (entry, index) in inventory.CardEntries.Select((entry, index) => (entry, index)))
                Offer(entry, index, entry.CreationResult?.Card ?? (object)entry);
            var purchases = run.CurrentMapPointHistoryEntry?.PlayerStats.FirstOrDefault(e => e.PlayerId == run.Players[seat].NetId);
            var relics = Offered(inventory.RelicEntries, entry => entry.Model, purchases?.BoughtRelics ?? []);
            foreach (var (entry, index) in inventory.RelicEntries.Select((entry, index) => (entry, index)))
                Offer(entry, index, relics[index]);
            var potions = Offered(inventory.PotionEntries, entry => entry.Model, purchases?.BoughtPotions ?? []);
            foreach (var (entry, index) in inventory.PotionEntries.Select((entry, index) => (entry, index)))
                Offer(entry, index, potions[index]);
            if (inventory.CardRemovalEntry is { } soloRemoval && run.Players.Count == 1) Offer(soloRemoval, 0, soloRemoval);
            else if (inventory.CardRemovalEntry is { } removal) {
                // The multiplayer removal service lists every removable deck card as its own offer, curses first
                // in deck order (sim run/mp/native_view.rs native_shop_offers, CardSelectCmd.FromDeckForRemoval),
                // under its deck index. The service is opened from the seat (BeginRemoval); while its deck
                // choice is open each card offer is a RemoveCard pick and the cancel is CancelRemoval
                // (encoder/multiplayer.rs MpPhase::Shop).
                var deck = run.Players[seat].Deck.Cards.ToList();
                foreach (var card in deck.Where(card => card.IsRemovable).OrderBy(card => card.Type == CardType.Curse ? 0 : 1)) {
                    FrameCaptureBudget.Check();
                    var row = new Element("Offer") { owner = owner, model = Model(card) }
                        .N("offer_order", deck.IndexOf(card)).F("Sold", !removal.IsStocked).F("OnSale", false);
                    if (removal.IsStocked) row.N("price", removal.Cost);
                    int parent = snapshot.Add(row);
                    int child = Card(snapshot, card, owner, parent, "None", null);
                    snapshot.Edge(parent, child, "Member");
                    if (!removing) continue;
                    handles[card] = parent;
                    screen.Targets[card] = child;
                    screen.Action(card, "RemoveCard");
                    screen.GoldCosts[card] = removal.IsStocked ? removal.Cost : null;
                }
                if (removing) {
                    handles[AiAdvisor.Options.Skip] = owner;
                    screen.Models[AiAdvisor.Options.Skip] = null;
                    screen.Action(AiAdvisor.Options.Skip, "CancelRemoval");
                } else {
                    handles[removal] = owner;
                    screen.Models[removal] = null;
                    screen.GoldCosts[removal] = null;
                    screen.Action(removal, "BeginRemoval");
                }
            }
        } else if (options.Any(option => option.Option is EventOption))
            EventRows(snapshot, run, seat, owner, options, handles, screen);
        // Only GameOptionAdapters.Treasure binds the solo treasure Skip without a reward index.
        else if (run.CurrentRoom is TreasureRoom mpTreasure && run.Players.Count > 1 &&
                 options.Any(option => option.Input is { kind: "OpenChest" } or { sync_kind: "treasure_vote" }))
            MultiplayerTreasureRows(snapshot, run, mpTreasure, seat, owner, options, handles, screen);
        else if (run.CurrentRoom is TreasureRoom treasure &&
                 options.Any(option => option.Input is { kind: "SkipRelic", reward_index: null } or { kind: "OpenChest" }))
            TreasureRows(snapshot, treasure, owner, options, handles, screen);
        else if (!combat) RewardRows(snapshot, run.Players[seat], owner, options, handles, screen);
    }
    // The solo treasure screen as the native encoder shows it (encoder/solo.rs, RunPhase::Treasure):
    // the chest, naming its relic once opened (NTreasureRoom.OpenChest shows the relic holders,
    // NTreasureRoom.cs:219-237), with the relic button and the Skip (the proceed button in skip
    // mode, NTreasureRoom.cs:176-185) acting on it and naming no model of their own.
    static void TreasureRows(Snapshot snapshot, TreasureRoom room, int owner,
        IReadOnlyList<AiAdvisor.LiveOption> options, Dictionary<object, int> handles, ScreenRows screen)
    {
        var relic = RecorderMod.ChestOpened(room) ? options.Select(option => option.Option).OfType<RelicModel>().FirstOrDefault() : null;
        int chest = snapshot.Add(new Element("Treasure") { owner = owner, model = relic is null ? null : Model(relic) });
        foreach (var option in options) {
            handles[option.Option] = chest;
            screen.Models[option.Option] = null;
            if (option.Input.kind == "SkipRelic") screen.Action(option.Option, "TreasureSkip");
            if (option.Input.kind == "OpenChest") screen.Action(option.Option, "TreasureOpen");
        }
    }
    // The multiplayer treasure room as encoder/multiplayer.rs mp_treasure shows it: the seat's chest (Revealed once
    // that seat opened it), how many seats opened theirs and how many votes are in; while it is closed its open, once
    // open an Offer per relic with every seat's vote as a Target edge and the seat's vote on each.
    static void MultiplayerTreasureRows(Snapshot snapshot, RunState run, TreasureRoom room, int seat, int owner,
        IReadOnlyList<AiAdvisor.LiveOption> options, Dictionary<object, int> handles, ScreenRows screen)
    {
        var synchronizer = RunManager.Instance.TreasureRoomRelicSynchronizer;
        bool opened = RecorderMod.ChestOpenedBy(room, run.Players[seat]);
        int chest = snapshot.Add(new Element("Treasure") { owner = owner }
            .N("claimed_count", run.Players.Count(player => RecorderMod.ChestOpenedBy(room, player)))
            .N("vote_count", run.Players.Count(player => synchronizer.GetPlayerVote(player).voteReceived))
            .F("Revealed", opened));
        foreach (var option in options) {
            if (option.Input.kind == "OpenChest") {
                handles[option.Option] = chest;
                screen.Models[option.Option] = null;
                screen.Action(option.Option, "TreasureOpen");
            }
        }
        if (!opened || synchronizer.CurrentRelics is not { } relics) return;
        foreach (var (relic, index) in relics.Select((relic, index) => (relic, index))) {
            // The native offer names no owner: the chest's relics are shared.
            int offer = snapshot.Add(new Element("Offer") { parent = chest, model = Model(relic) }
                .N("offer_order", index));
            foreach (var player in run.Players)
                if (synchronizer.GetPlayerVote(player) is { voteReceived: true, index: { } vote } && vote == index)
                    snapshot.Edge(handles[player], offer, "Target");
            handles[relic] = offer;
            screen.Action(relic, "TreasureVote");
        }
    }
}

// Optional (GameDependencies.Optional): on a game build where Upgraded cannot run, rest-site and card-selection advice
// observe the cards without their upgraded preview. Outside LiveObservation, whose types the live vocabulary census
// keeps closed to reflection.
static class UpgradePreviews
{
    internal static readonly bool Usable = GameDependencies.Current.Usable(
        typeof(UpgradePreviews).GetMethod(nameof(Upgraded), BindingFlags.NonPublic | BindingFlags.Static)!);

    [MethodImpl(MethodImplOptions.NoInlining)]
    internal static CardModel Upgraded(CardModel card)
    {
        var upgraded = (CardModel)card.MutableClone();
        upgraded.UpgradeInternal();
        return upgraded;
    }
}
