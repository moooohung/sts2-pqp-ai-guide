using System.Reflection;
using System.Text.Json;
using HarmonyLib;
using HumanPlayRecorder.Ai;
using MegaCrit.Sts2.Core.CardSelection;
using MegaCrit.Sts2.Core.Combat;
using MegaCrit.Sts2.Core.Commands;
using MegaCrit.Sts2.Core.Entities.Cards;
using MegaCrit.Sts2.Core.Entities.Creatures;
using MegaCrit.Sts2.Core.Entities.Merchant;
using MegaCrit.Sts2.Core.Entities.Players;
using MegaCrit.Sts2.Core.GameActions;
using MegaCrit.Sts2.Core.GameActions.Multiplayer;
using MegaCrit.Sts2.Core.Models;
using MegaCrit.Sts2.Core.Multiplayer;
using MegaCrit.Sts2.Core.Multiplayer.Game;
using MegaCrit.Sts2.Core.Multiplayer.Messages.Game;
using MegaCrit.Sts2.Core.Multiplayer.Messages.Game.Sync;
using MegaCrit.Sts2.Core.Multiplayer.Serialization;
using MegaCrit.Sts2.Core.Multiplayer.Transport;
using MegaCrit.Sts2.Core.Rewards;
using MegaCrit.Sts2.Core.Rooms;
using MegaCrit.Sts2.Core.Runs;

namespace HumanPlayRecorder;

public static partial class RecorderMod
{
    sealed record AiSelectorContext(string Kind, CardSelectorPrefs Prefs, bool LosesCards);
    sealed record AiSelector(CardModel[] Cards, AiSelectorContext Context)
    {
        public List<CardModel> Selected { get; } = new();
    }
    sealed record AiPublication(AiSeatDecisionLoop Loop, long Generation, bool Live);
    internal sealed record AiReadyDecision(Player Player, AiAdvisor.LiveOption Option,
        RunState Run, AbstractRoom? Room, long Fingerprint, bool Live);
    /// <summary>What one command invocation sets up for the AI seat's choice it is about to reserve: its own default,
    /// card selection, bundles and observed selection. Player stays null for a command of any other seat.</summary>
    sealed class AiStaged
    {
        public Player? Player;
        public object? SelectionBefore;
        public AiSelectorContext? Context;
        public Func<PlayerChoiceResult>? Native;
        public AiSelector? Selector;
        public IReadOnlyList<IReadOnlyList<CardModel>>? Bundles;
        public IReadOnlyList<Player>? MendTargets;
        public object? Selection;
        public bool Reserved;
    }
    // Commands between their prefix and their first await, innermost last: a prefix pushes its record and its
    // finalizer (AiStageEnd) pops it. The seat's first choice reserved while its record is innermost is that
    // command's, as every game command reserves before it first awaits. A record nothing reserved is dropped, so no
    // other wait can take what it set up.
    static readonly List<AiStaged> aiStaging = new();
    // Records claimed by the choice id reserved for them, until that choice's wait opens.
    static readonly Dictionary<(Player Player, uint Choice), AiStaged> aiReserved = new();
    // The card rewards each AI seat is selecting now.
    static readonly Dictionary<Player, List<CardReward>> aiCardRewards = new();
    /// <summary>One wait of an AI seat the game has not answered yet, with everything that answers it, bound to it
    /// alone: what its command set up for its choice id (default, card selection, bundles, observed selection), the
    /// typed skip of the game code waiting for it and, for a card reward's own wait, that reward (AiTaggedWait).</summary>
    sealed class AiChoice(uint id, AiStaged? staged)
    {
        public readonly uint Id = id;
        public readonly Func<PlayerChoiceResult>? Native = staged?.Native;
        public readonly AiSelector? Selector = staged?.Selector;
        public readonly IReadOnlyList<IReadOnlyList<CardModel>>? Bundles = staged?.Bundles;
        public readonly IReadOnlyList<Player>? MendTargets = staged?.MendTargets;
        public readonly object? Selection = staged?.Selection;
        public PlayerChoiceResult? Skip;
        public CardReward? Reward;
    }
    // Every unanswered wait of each AI seat, oldest first. The newest is the one the seat answers, defaults and
    // escalates, from its own context only; once it is answered the next newest is.
    static readonly Dictionary<Player, List<AiChoice>> aiWaitingChoices = new();
    static AiChoice? AiPendingChoice(Player player) => aiWaitingChoices.TryGetValue(player, out var open) ? open[^1] : null;
    /// <summary>The seat's unanswered waits, oldest first, each with its typed skip or none.</summary>
    internal static (uint Id, PlayerChoiceResult? Skip)[] AiOpenChoices(Player player) =>
        aiWaitingChoices.TryGetValue(player, out var open) ? open.Select(choice => (choice.Id, choice.Skip)).ToArray() : [];
    /// <summary>Opens a wait of an AI seat on top of those still open, taking what its command set up for this choice
    /// id, and shows its selection. Returns what closes this wait alone when the game has its answer.</summary>
    internal static Action AiOpenChoice(Player player, uint choiceId)
    {
        aiReserved.Remove((player, choiceId), out var staged);
        var choice = new AiChoice(choiceId, staged);
        if (!aiWaitingChoices.TryGetValue(player, out var open)) aiWaitingChoices[player] = open = new();
        open.Add(choice);
        LiveObservation.ShowSelection(player, choice.Selection);
        return () => {
            if (!aiWaitingChoices.TryGetValue(player, out var still)) return;
            bool newest = still[^1] == choice;
            if (!still.Remove(choice)) return;
            if (still.Count == 0) aiWaitingChoices.Remove(player);
            if (newest) {
                aiFallbackDeadline.Progress(player);
                if (still.Count > 0) LiveObservation.ShowSelection(player, still[^1].Selection);
                else LiveObservation.ForgetSelection(player);
            }
            MarkAdvisorDirty();
        };
    }
    static AiStaged AiStageBegin()
    {
        var staged = new AiStaged();
        aiStaging.Add(staged);
        return staged;
    }
    /// <summary>The finalizer of every command that stages for an AI seat: drops its record, claimed or not.</summary>
    internal static void AiStageEnd()
    {
        if (aiStaging.Count > 0) aiStaging.RemoveAt(aiStaging.Count - 1);
    }
    static void AiStageFor(AiStaged staged, Player player)
    {
        staged.Player = player;
        staged.SelectionBefore = LiveObservation.CurrentSelection(player);
    }
    // The innermost command's record when it stages for this seat and has not reserved its choice yet.
    static AiStaged? AiStaging(Player player) =>
        aiStaging is [.., var top] && top.Player == player && !top.Reserved ? top : null;
    static void AiCardRewardBegin(Reward __instance)
    {
        if (__instance is not CardReward reward || !AiOwned(reward.Player)) return;
        if (!aiCardRewards.TryGetValue(reward.Player, out var open)) aiCardRewards[reward.Player] = open = new();
        open.Add(reward);
    }
    static void AiCardRewardEnd(Reward __instance, Task<bool>? __result)
    {
        if (__instance is not CardReward reward || !aiCardRewards.TryGetValue(reward.Player, out var open)) return;
        if (__result is null) open.Remove(reward);
        else __result.ContinueWith(_ => open.Remove(reward), TaskContinuationOptions.ExecuteSynchronously);
    }
    /// <summary>The card reward a card reward's own wait answers: the seat's one open card reward. With several open
    /// the wait cannot be told which it is, so it gets none.</summary>
    static CardReward? AiOpenCardReward(Player player) =>
        aiCardRewards.TryGetValue(player, out var open) && open.Count == 1 ? open[0] : null;
    static readonly Dictionary<Player, List<RewardsSet>> aiRewardSets = new();
    static readonly Dictionary<Player, Task> aiBusy = new();
    static readonly Dictionary<Reward, Task> aiRewardInFlight = new();
    static readonly Dictionary<int, AiPublication> aiPublications = new();
    static readonly HashSet<(Player Player, AbstractRoom Room, string Kind)> aiRoomInputs = new();
    static readonly AsyncLocal<Player?> aiPurchasePlayer = new();
    static readonly HashSet<(ulong Player, int Act)> aiActVotes = new();
    static int? aiPendingAct;

    internal static void InstallAiTeammates(GamePatcher harmony)
    {
        AiReadinessGuard(typeof(RunManager), typeof(MegaCrit.Sts2.Core.Rooms.RoomType),
            typeof(MegaCrit.Sts2.Core.Rooms.AbstractRoom).Assembly.GetTypes());
        InstallAiFallback(harmony);
        InstallAiOwnerRules(harmony);
        InstallAiCrystalSphere(harmony);
        var combat = MegaCrit.Sts2.Core.Combat.CombatManager.Instance;
        harmony.Activate(() => combat.CombatWon += AiCelebrate, () => combat.CombatWon -= AiCelebrate);
        foreach (var method in typeof(CardSelectCmd).GetMethods(BindingFlags.Public | BindingFlags.Static)
            .Where(method => method.Name.StartsWith("From", StringComparison.Ordinal)))
            harmony.Patch(method, prefix: new HarmonyMethod(typeof(RecorderMod), nameof(AiSelectorPrefs)) { priority = Priority.First },
                finalizer: new HarmonyMethod(typeof(RecorderMod), nameof(AiStageEnd)));
        harmony.Patch(AccessTools.Method(typeof(PlayerChoiceSynchronizer), nameof(PlayerChoiceSynchronizer.WaitForRemoteChoice)),
            postfix: new HarmonyMethod(typeof(RecorderMod), nameof(AiWaitForChoice)));
        AiTagWaiters(harmony, AiChoiceWaiters());
        harmony.Patch(AccessTools.Method(typeof(PlayerChoiceSynchronizer), nameof(PlayerChoiceSynchronizer.ReserveChoiceId)),
            postfix: new HarmonyMethod(typeof(RecorderMod), nameof(AiChoiceReserved)));
        harmony.Patch(AccessTools.Method(typeof(PlayerChoiceSynchronizer), nameof(PlayerChoiceSynchronizer.SyncLocalChoice)),
            postfix: new HarmonyMethod(typeof(RecorderMod), nameof(AiHumanChoiceAnswered)));
        harmony.Patch(AccessTools.Method(typeof(RewardsSetSynchronizer), nameof(RewardsSetSynchronizer.BeginRewardsSet)),
            postfix: new HarmonyMethod(typeof(RecorderMod), nameof(AiRewardsSet)));
        harmony.Patch(AccessTools.Method(typeof(Reward), nameof(Reward.SelectUnsynchronized)),
            prefix: new HarmonyMethod(typeof(RecorderMod), nameof(AiCardRewardBegin)),
            postfix: new HarmonyMethod(typeof(RecorderMod), nameof(AiRewardBusy)),
            finalizer: new HarmonyMethod(typeof(RecorderMod), nameof(AiCardRewardEnd)));
        harmony.Patch(AccessTools.Method(typeof(RestSiteSynchronizer), "ChooseOption"),
            postfix: new HarmonyMethod(typeof(RecorderMod), nameof(AiRestBusy)));
        harmony.Patch(AccessTools.Method(typeof(EventSynchronizer), "ChooseOptionForEvent"),
            postfix: new HarmonyMethod(typeof(RecorderMod), nameof(AiEventBusy)));
        harmony.Patch(AccessTools.Method(typeof(ActionQueueSynchronizer), nameof(ActionQueueSynchronizer.RequestEnqueue)),
            postfix: new HarmonyMethod(typeof(RecorderMod), nameof(AiProtocolAction)));
        harmony.Patch(AccessTools.Method(typeof(GameActionPlayerChoiceContext), nameof(GameActionPlayerChoiceContext.SignalPlayerChoiceEnded)),
            prefix: new HarmonyMethod(typeof(RecorderMod), nameof(AiResumeContext)));
        harmony.Patch(AccessTools.Method(typeof(HookPlayerChoiceContext), nameof(HookPlayerChoiceContext.SignalPlayerChoiceBegun)),
            prefix: new HarmonyMethod(typeof(RecorderMod), nameof(AiHookContext)));
        // SetUpSavedMultiplayer is async: a postfix on it runs at its first await, before
        // InitializeShared creates the message buffer. Every multiplayer setup passes
        // InitializeRunLobby synchronously after that buffer exists.
        harmony.Patch(AccessTools.Method(typeof(RunManager), "InitializeRunLobby"),
            postfix: new HarmonyMethod(typeof(RecorderMod), nameof(AiSetUp)));
        harmony.Patch(AccessTools.Method(typeof(RunManager), nameof(RunManager.CleanUp)),
            prefix: new HarmonyMethod(typeof(RecorderMod), nameof(ClearAiTeammates)));
        foreach (var method in typeof(RewardSynchronizer).GetMethods().Where(method => method.Name.StartsWith("SyncLocal", StringComparison.Ordinal)))
            harmony.Patch(method, prefix: new HarmonyMethod(typeof(RecorderMod), nameof(AiPurchaseSync)));
        var hostSend = AccessTools.FirstMethod(typeof(NetHostGameService), m =>
            m.Name == nameof(NetHostGameService.SendMessage) && m.IsGenericMethodDefinition && m.GetParameters().Length == 1);
        harmony.Patch(hostSend.MakeGenericMethod(typeof(RewardObtainedMessage)),
            prefix: new HarmonyMethod(typeof(RecorderMod), nameof(AiPurchaseReward)));
        harmony.Patch(hostSend.MakeGenericMethod(typeof(GoldLostMessage)),
            prefix: new HarmonyMethod(typeof(RecorderMod), nameof(AiPurchaseGold)));
        harmony.Patch(AccessTools.Method(typeof(OneOffSynchronizer), nameof(OneOffSynchronizer.DoLocalTreasureRoomRewards)),
            postfix: new HarmonyMethod(typeof(RecorderMod), nameof(AiTreasureOpened)));
        harmony.Patch(AccessTools.Method(typeof(CombatStateSynchronizer), nameof(CombatStateSynchronizer.StartSync)),
            postfix: new HarmonyMethod(typeof(RecorderMod), nameof(AiCombatStateSync)));
    }

    // Every peer's StartSync sends its own player; the run waits for all lobby
    // IDs. A virtual seat has no game of its own, so the host sends the AI
    // player's state through the native peer path when the sync begins.
    static void AiCombatStateSync(INetGameService ____netService, RunState ____runState,
        TaskCompletionSource? ____syncCompletionSource)
    {
        if (____syncCompletionSource is null || ____netService.Type != NetGameType.Host) return;
        foreach (var player in ____runState.Players.Where(p => MultiplayerAi.IsAi(p.NetId)).ToArray())
            MultiplayerAi.Submit(____netService, player.NetId, new SyncPlayerDataMessage { player = player.ToSerializable() });
    }

    static bool AiOwned(Player player) => MultiplayerAi.HostsAi && MultiplayerAi.IsAi(player.NetId);
    static void AiHookContext(HookPlayerChoiceContext __instance, ref ulong ____localPlayerId)
    {
        // This context's controller lives on the host. Only its routing identity
        // changes; LocalContext and the player's game state remain untouched.
        if (__instance.Owner is { } player && AiOwned(player)) ____localPlayerId = player.NetId;
    }
    static void AiResumeContext(GameActionPlayerChoiceContext __instance)
    {
        if (MultiplayerAi.HostsAi && MultiplayerAi.IsAi(__instance.Action.OwnerId) &&
            !MegaCrit.Sts2.Core.TestSupport.TestFlags.ShouldSendResumeForRemotePlayers)
            RunManager.Instance.ActionQueueSynchronizer.RequestResumeActionAfterPlayerChoice(__instance.Action);
    }
    static void AiSetUp(INetGameService netService)
    {
        if (!netService.Type.IsMultiplayer()) return;
        ClearAiTeammates();
        RunManager.Instance.RunLocationTargetedBuffer.RegisterMessageHandler<AiShopPurchaseMessage>(AiPurchaseMessage);
    }
    static void ClearAiTeammates()
    {
        ClearAiPresence();
        aiFallbackDeadline.Clear();
        aiFallbackEscalation.Clear();
        aiLastResortTaken = false;
        aiHumanChoices.Clear();
        foreach (var publication in aiPublications.Values) publication.Loop.Invalidate();
        aiPublications.Clear();
        aiReserved.Clear();
        aiCardRewards.Clear();
        aiWaitingChoices.Clear();
        aiRewardSets.Clear();
        aiBusy.Clear();
        aiRewardInFlight.Clear();
        aiRewardOutcomes.Clear();
        aiRoomInputs.Clear();
        aiActVotes.Clear();
        aiPendingAct = null;
    }

    internal static void AiSelectorPrefs(MethodBase __originalMethod, object[] __args)
    {
        // First, so AiStageEnd pops this command's record even when what follows throws.
        var staged = AiStageBegin();
        var parameters = __originalMethod.GetParameters();
        Player? player = __args.OfType<Player>().FirstOrDefault() ??
            __args.OfType<IReadOnlyList<CardModel>>().FirstOrDefault()?.FirstOrDefault()?.Owner;
        if (player is null || !AiOwned(player)) return;
        CardSelectorPrefs? prefs = __args.OfType<CardSelectorPrefs>().Cast<CardSelectorPrefs?>().FirstOrDefault();
        if (prefs is null) {
            bool canSkip = Array.FindIndex(parameters, parameter => parameter.Name == "canSkip") is int at &&
                at >= 0 && __args[at] is true;
            prefs = AiSingleScreenPrefs(canSkip);
        }
        string name = __originalMethod.Name;
        string kind = name == nameof(CardSelectCmd.FromChooseACardScreen) ? "index" :
            name.Contains("SimpleGrid", StringComparison.Ordinal) ? "indexes" :
            name.Contains("Deck", StringComparison.Ordinal) ? "deck" : "combat";
        bool loses = AiLeastHarm.SelectionLosesCards(name, prefs.Value);
        AiStageFor(staged, player);
        staged.Context = new(kind, prefs.Value, loses);
        if (__args.OfType<IReadOnlyList<CardModel>>().FirstOrDefault() is { } offered) {
            var candidates = offered.ToArray();
            var bounds = prefs.Value;
            staged.Native = () => AiDefaultSelector(candidates, kind, bounds, loses);
        }
        if (__args.OfType<IReadOnlyList<IReadOnlyList<CardModel>>>().FirstOrDefault() is { } bundles) {
            staged.Bundles = bundles;
            staged.Native = () => PlayerChoiceResult.FromIndex(AiLeastHarm.BundleIndex(bundles));
        }
        var context = __args.OfType<PlayerChoiceContext>().FirstOrDefault();
        var source = __args.OfType<AbstractModel>().FirstOrDefault() ?? context?.LastInvolvedModel;
        var pile = __args.OfType<CardPile>().FirstOrDefault();
        var enchantment = __args.OfType<EnchantmentModel>().FirstOrDefault();
        int amount = Array.FindIndex(parameters, parameter => parameter.Name == "amount") is int index && index >= 0
            ? (int)__args[index] : 0;
        LiveObservation.RememberSelection(player, prefs.Value, pile?.Type.ToString() ??
            (kind == "deck" ? "Deck" : "Hand"), source, enchantment, amount);
    }
    // The native choose-a-card screen takes a card on click. The (min 0, max 1)
    // constructor would demand a confirm the observation never offers
    // (RememberSingleSelection), so a skippable pick (Lead Paperweight) toggled forever.
    internal static CardSelectorPrefs AiSingleScreenPrefs(bool canSkip) =>
        new(CardSelectorPrefs.UpgradeSelectionPrompt, canSkip ? 0 : 1, 1) { RequireManualConfirmation = false };
    /// <summary>Toggles one card of an AI selection; true when the selection is complete and is submitted now.</summary>
    internal static bool AiToggleSelection(List<CardModel> selected, CardModel card, CardSelectorPrefs prefs)
    {
        if (!selected.Remove(card)) selected.Add(card);
        return !prefs.RequireManualConfirmation && selected.Count >= prefs.MaxSelect;
    }
    static void AiOfferSelection(Player player, CardModel[] candidates)
    {
        if (AiStaging(player) is not { Context: { } context } staged) return;
        staged.Selector = new(candidates, context);
        staged.Native = () => AiDefaultSelector(candidates, context.Kind, context.Prefs, context.LosesCards);
    }
    static void AiWaitForChoice(Player player, uint choiceId, ref Task<PlayerChoiceResult> __result)
    {
        if (!MultiplayerAi.IsAi(player.NetId)) {
            __result = AiHumanAwaitChoice(__result, player, choiceId);
            return;
        }
        if (!MultiplayerAi.HostsAi) return;
        // A tagged game waiter records its typed skip once this returns (AiTaggedWait); any other wait has none.
        __result = AiAwaitChoice(__result, choiceId, AiOpenChoice(player, choiceId));
        Godot.GD.Print($"[HumanPlayRecorder] AI choice wait seat={run?.GetPlayerSlotIndex(player)} choice={choiceId} " +
            $"default={AiPendingChoice(player)?.Native is not null}");
        MarkAdvisorDirty();
    }
    static async Task<PlayerChoiceResult> AiAwaitChoice(Task<PlayerChoiceResult> task, uint choiceId, Action close)
    {
        try { return await task; }
        catch (Exception error) {
            Godot.GD.Print($"[HumanPlayRecorder] AI choice wait failed choice={choiceId} error={error.GetType().Name}");
            throw;
        }
        finally { close(); }
    }
    static void AiRewardsSet(RewardsSet set)
    {
        if (!AiOwned(set.Player)) return;
        if (!aiRewardSets.TryGetValue(set.Player, out var stack)) aiRewardSets[set.Player] = stack = new();
        stack.Add(set);
        MarkAdvisorDirty();
    }
    static void AiRewardBusy(Reward __instance, Task<bool> __result)
    {
        if (MultiplayerAi.IsAi(__instance.Player.NetId)) {
            aiRewardOutcomes[__instance] = __result;
            var tracked = AiTrack(__result);
            aiRewardInFlight[__instance] = tracked;
            aiBusy[__instance.Player] = tracked;
        }
    }
    static void AiRestBusy(Player player, Task<bool> __result)
    {
        if (AiOwned(player)) aiBusy[player] = AiTrack(__result);
    }
    static void AiEventBusy(Player player, List<Task> ____pendingOptionTasks)
    {
        if (AiOwned(player) && ____pendingOptionTasks.LastOrDefault() is { } task)
            aiBusy[player] = AiTrack(task);
    }
    static async Task AiTrack(Task task)
    {
        try { await task; }
        catch (OperationCanceledException) { }
        catch (Exception error) { Godot.GD.Print("[HumanPlayRecorder] AI action failed: " + error); }
        finally { MarkAdvisorDirty(); }
    }

    static IReadOnlyList<AiAdvisor.LiveOption> AiOptions(Player player) => AiScreenOptions(player, out _);
    /// <summary>The AI seat's legal options and the screen feature whose advice they are (null: none waits).</summary>
    internal static IReadOnlyList<AiAdvisor.LiveOption> AiScreenOptions(Player player, out GameFeature? screen)
    {
        int seat = run!.GetPlayerSlotIndex(player);
        var manager = RunManager.Instance;
        screen = null;
        // A remote choice is answered from its own wait's context only.
        if (AiPendingChoice(player) is { } waiting) {
            LiveObservation.ShowSelection(player, waiting.Selection);
            if (waiting.Reward is { } reward) {
                screen = GameFeature.CardRewardAdvice;
                return GameOptionAdapters.CardReward(seat, reward, rewardIndices[reward])
                    .Where(option => AiRewardSetOf(player, reward)?.DisallowSkipping != true ||
                        option.Action != AiAdvisor.DecisionAction.Skip).ToArray();
            }
            if (waiting.Selector is { } selector) {
                screen = GameFeature.CardSelectionAdvice;
                return LiveObservation.SelectionOptions(seat, player, selector.Cards);
            }
            if (waiting.Bundles is { } bundles) {
                screen = GameFeature.CardRewardAdvice;
                return GameOptionAdapters.Bundles(seat, bundles);
            }
            if (waiting.MendTargets is { } targets) {
                screen = GameFeature.RestSiteAdvice;
                return GameOptionAdapters.MendTargets(run, seat, targets);
            }
            throw new AdviceUnavailableException(AdviceReason.StateNotExposed, "AI_REMOTE_CHOICE_DOMAIN_UNAVAILABLE");
        }
        if (aiRewardSets.TryGetValue(player, out var sets)) {
            sets.RemoveAll(set => manager.RewardsSetSynchronizer.IsRewardsSetCompleted(set));
            if (sets.LastOrDefault() is { } set) {
                screen = GameFeature.RewardsAdvice;
                return AiRewardSelecting(set) ? [] : GameOptionAdapters.Rewards(seat, set);
            }
        }
        if (aiBusy.TryGetValue(player, out var busy) && !busy.IsCompleted ||
            manager.NetService.IsGameLoading) return [];
        // The executor animates one queued action at a time; it is not an input
        // lock. Like a real peer, another combat seat can already queue its input.
        if (manager.ActionExecutor.IsRunning && run.CurrentRoom is not CombatRoom) return [];
        if (MegaCrit.Sts2.Core.Nodes.Screens.Map.NMapScreen.Instance is
            { IsOpen: true, IsTravelEnabled: true, IsTraveling: false } || AiRoomFinished(player)) {
            if (manager.MapSelectionSynchronizer.GetVote(player).HasValue) return [];
            screen = GameFeature.MapAdvice;
            return GameOptionAdapters.Map(run, player);
        }
        if (run.CurrentRoom is CombatRoom combat) {
            screen = GameFeature.CombatAdvice;
            return GameOptionAdapters.Combat(run, player, combat.CombatState);
        }
        // Event, rest site and treasure are read from their synchronizers, so a room type this mod does not know
        // that hosts them still offers their options.
        if (AiOpenEvent(player) is { } model) {
            screen = GameFeature.EventAdvice;
            return GameOptionAdapters.Events(seat, model.CurrentOptions);
        }
        if (AiRestSiteOpen(player)) {
            screen = GameFeature.RestSiteAdvice;
            return GameOptionAdapters.Rest(seat, manager.RestSiteSynchronizer.GetOptionsForPlayer(player));
        }
        if (manager.TreasureRoomRelicSynchronizer.CurrentRelics is { } relics) {
            if (aiRoomInputs.Contains((player, run.CurrentRoom,
                "treasure_vote:" + TreasureRound(manager.TreasureRoomRelicSynchronizer)))) return [];
            // An AI seat's chest opens with the host's (AiTreasureOpened); the native seat votes only once its own
            // chest is open (multiplayer.rs mp_treasure), so it waits until then.
            if (run.CurrentRoom is not TreasureRoom room || !ChestOpenedBy(room, player)) return [];
            screen = GameFeature.TreasureAdvice;
            return GameOptionAdapters.Treasure(seat, relics, true, true);
        }
        if (run.CurrentRoom is MerchantRoom merchant) {
            if (aiRoomInputs.Contains((player, merchant, "shop_done"))) return [];
            screen = GameFeature.ShopAdvice;
            return GameOptionAdapters.Shop(run, player, merchant);
        }
        return [];
    }

    // A real peer opens the map and votes as soon as its own part of the room is done,
    // while others still read rewards; the game accepts votes from the room's entry on.
    static bool AiRoomFinished(Player player)
    {
        if (run!.Players.Count < 2 || run.CurrentRoom is not { } room || run.Map is MegaCrit.Sts2.Core.Map.NullActMap ||
            run.CurrentMapPoint?.PointType == MegaCrit.Sts2.Core.Map.MapPointType.Boss) return false;
        var manager = RunManager.Instance;
        return room switch {
            // Rewards are offered a moment after the win; until then the room is not done.
            CombatRoom combat => !CombatManager.Instance.IsInProgress &&
                aiCombatWon is { } won && ReferenceEquals(won.Room, combat) &&
                System.Diagnostics.Stopwatch.GetTimestamp() - won.At > 2 * System.Diagnostics.Stopwatch.Frequency,
            EventRoom => manager.EventSynchronizer.GetEventForPlayer(player).IsFinished,
            RestSiteRoom => manager.RestSiteSynchronizer.GetChosenOptionIndex(player.NetId).HasValue,
            TreasureRoom => manager.TreasureRoomRelicSynchronizer.GetPlayerVote(player).voteReceived,
            MerchantRoom merchant => aiRoomInputs.Contains((player, merchant, "shop_done")),
            // A room this mod does not know is done for the seat once every human voted to leave it.
            _ => AiRoomExitOwed(player) is not null,
        };
    }

    static int? AiParent(Player player)
    {
        if (advisorSelectors.TryGetValue(player, out var selector) &&
            pendingInputs.TryGetValue(selector.Sequence, out var pending)) return pending.ParentSequence;
        int seat = run!.GetPlayerSlotIndex(player);
        return pendingInputs.LastOrDefault(pair => pair.Value.player == seat &&
            pair.Value.kind == "OpenReward").Value?.InputSequence;
    }
    static long AiReplayFingerprint(ReplayCheckpoint checkpoint, IReadOnlyList<AiAdvisor.LiveOption> options)
    {
        byte[] json = JsonSerializer.SerializeToUtf8Bytes(new {
            checkpoint, options = options.Select(option => option.Binding)
        }, RecordingFormat.Json);
        return System.Buffers.Binary.BinaryPrimitives.ReadInt64LittleEndian(
            System.Security.Cryptography.SHA256.HashData(json));
    }
    static void AiPublished(int seat, long fingerprint, IReadOnlyList<AiAdvisor.LiveOption> options, bool live = true)
    {
        if (run is null || !AiOwned(run.Players[seat])) return;
        var loop = aiPublications.TryGetValue(seat, out var publication) ? publication.Loop : new AiSeatDecisionLoop();
        aiPublications[seat] = new(loop, loop.Publish(fingerprint, options), live);
    }
    static bool AiTryPrepare(Player player, IReadOnlyList<AiAdvisor.LiveOption> current,
        List<AiReadyDecision> ready)
    {
        int seat = run!.GetPlayerSlotIndex(player);
        // A searched decision waits for its search, at most AiAdvisor.SearchWaitSeconds after capture
        // and never past the seat's fallback deadline (AiAdvisor.SeatDeadline).
        if (!aiPublications.TryGetValue(seat, out var publication) ||
            AiAdvisor.AdviceForSeat(seat) is not { Count: > 0 } advice || AiAdvisor.AwaitingSearch(seat)) {
            AiSuspendPresence(player);
            return false;
        }
        long signature = AiDecisionFingerprint(run, seat, current, publication.Live);
        string? searched = AiAdvisor.SearchChoiceForSeat(seat);
        if (!publication.Loop.TryPeek(publication.Generation, signature, current, advice, out var chosen, searched, AiReopensClosedCardReward)) {
            // A teammate's action changes the shared snapshot. Await fresh advice
            // without restarting this seat's clock if the policy keeps its action.
            AiSuspendPresence(player);
            return false;
        }
        if (!AiThink(player, chosen!, current, advice)) return true;
        if (!publication.Loop.TryTake(publication.Generation, signature, current, advice, out chosen, searched, AiReopensClosedCardReward)) return false;
        // Revoke this seat's result before entering code which may synchronously
        // enqueue/complete an action or request a nested choice. Other seats keep
        // theirs: each is re-projected and must match the live state (TryTake).
        AiAdvisor.InvalidateSeat(seat);
        advisorCaptured.Remove(seat);
        publication.Loop.Invalidate();
        MarkAdvisorDirty();
        // Prepare the whole frame before the first enqueue can mutate a card's
        // queued flag or synchronously enter an effect.
        ready.Add(new(player, chosen!, run, run.CurrentRoom, signature, publication.Live));
        return true;
    }
    // Reward-reopen guard: a card reward this AI closed without taking a card (C#
    // CardReward.OnSelect returned false; NRewardButton re-enables it) is not opened again
    // on the same rewards screen, or a greedy teammate would open and skip it forever.
    static bool AiReopensClosedCardReward(AiAdvisor.LiveOption option) =>
        option.Action == AiAdvisor.DecisionAction.OpenReward &&
        option.Option is MegaCrit.Sts2.Core.Rewards.CardReward reward && AiRewardFailed(reward);
    static long AiDecisionFingerprint(RunState state, int seat, IReadOnlyList<AiAdvisor.LiveOption> current, bool live)
    {
        if (!live) return AiReplayFingerprint(ReplayCheckpoints.Capture(state, rewardIndices.Keys), current);
        // Dispatch runs after capture's scope closes; live previews still require
        // a bounded projection. A surrounding capture budget remains authoritative.
        using var budget = new FrameCaptureBudget(System.Diagnostics.Stopwatch.GetTimestamp,
            (long)(System.Diagnostics.Stopwatch.Frequency * AiCaptureMilliseconds / 1000));
        return LiveObservation.Signature(state, seat, current);
    }

    internal static void AiDispatchReady(IReadOnlyList<AiReadyDecision> ready)
    {
        AiIsolateFallback(ready, entry => {
            if (run is not { } activeRun || !ReferenceEquals(activeRun, entry.Run) ||
                !ReferenceEquals(activeRun.CurrentRoom, entry.Room)) return;
            AiClearPresence(entry.Player);
            var current = AiOptions(entry.Player);
            if (!current.Any(option => option.Legal &&
                option.Binding == entry.Option.Binding && option.Action == entry.Option.Action &&
                ReferenceEquals(option.Option, entry.Option.Option) &&
                ReferenceEquals(option.Target, entry.Option.Target))) return;
            // Legality alone is insufficient: an earlier enqueue can synchronously
            // change shared gameplay while this exact action remains legal.
            if (AiDecisionFingerprint(entry.Run, entry.Run.GetPlayerSlotIndex(entry.Player), current, entry.Live) !=
                entry.Fingerprint) {
                MarkAdvisorDirty();
                return;
            }
            AiExecute(entry.Player, entry.Option);
        }, (entry, error) => AdvisorTrace($"AI dispatch seat={run!.GetPlayerSlotIndex(entry.Player)} error={error.GetType().Name}"));
    }
    static void AiSubmit(Player player, MegaCrit.Sts2.Core.Multiplayer.Serialization.INetMessage message) =>
        MultiplayerAi.Submit(RunManager.Instance.NetService, player.NetId, message);
    static void AiEnqueue(Player player, GameAction action)
    {
        var queue = RunManager.Instance.ActionQueueSet;
        GameAction? enqueued = null;
        void Capture(GameAction queued) { if (queued.OwnerId == player.NetId) enqueued ??= queued; }
        queue.ActionEnqueued += Capture;
        try {
            AiSubmit(player, new RequestEnqueueActionMessage {
                action = action.ToNetAction(), location = RunManager.Instance.RunLocationTargetedBuffer.CurrentLocation
            });
        }
        finally { queue.ActionEnqueued -= Capture; }
        // A paused player queue holds the action without changing any state, so
        // without this the seat would resubmit the same decision every frame.
        if (enqueued is not null) aiBusy[player] = AiTrack(enqueued.CompletionTask);
    }

    // The 5 s fallback clock is never reset here. It runs on what the game waits
    // for (AiFallbackFrame's decision identity), so only the game moving on
    // restarts it; an action the game ignores or a select/deselect loop cannot.
    static void AiExecute(Player player, AiAdvisor.LiveOption option)
    {
        var input = option.Input;
        var manager = RunManager.Instance;
        var location = manager.RunLocationTargetedBuffer.CurrentLocation;
        if (AiPendingChoice(player) is { Id: var choiceId } waiting) {
            LiveObservation.ShowSelection(player, waiting.Selection);
            PlayerChoiceResult result;
            if (waiting.Reward is { } cardReward) {
                if (input.kind == "Skip" && (!cardReward.CanSkip || AiRewardSetOf(player, cardReward)?.DisallowSkipping == true))
                    throw new InvalidOperationException("AI cannot skip a mandatory card reward");
                int? index = input.index;
                if (input.kind is "RerollCardReward" or "SacrificeCardReward") {
                    string id = input.kind == "RerollCardReward" ? "REROLL" : "SACRIFICE";
                    var alternatives = MegaCrit.Sts2.Core.Entities.CardRewardAlternatives.CardRewardAlternative.Generate(cardReward);
                    int alternative = alternatives.ToList().FindIndex(alternative => alternative.OptionId == id);
                    if (alternative < 0) throw new InvalidOperationException("AI reward " + id + " is no longer available");
                    index = cardReward.Cards.Count() + alternative;
                }
                result = PlayerChoiceResult.FromIndex(input.kind == "Skip" ? null : index);
            }
            else if (input.kind == "PickCardBundle" && waiting.Bundles is not null) result = PlayerChoiceResult.FromIndex(input.index);
            // MendRestSiteOption.OnSelect's remote branch heals the player named, none when cancelled.
            else if (waiting.MendTargets is not null)
                result = PlayerChoiceResult.FromPlayerId(option.Option is GameOptionAdapters.MendTarget mend ? mend.Player.NetId : null);
            else if (waiting.Selector is { } selector) {
                if (ReferenceEquals(option.Option, AiAdvisor.Options.Skip)) selector.Selected.Clear();
                if (option.Action != AiAdvisor.DecisionAction.Confirm && option.Option is CardModel card) {
                    bool complete = AiToggleSelection(selector.Selected, card, selector.Context.Prefs);
                    LiveObservation.RememberSelectedCards(player, selector.Selected);
                    if (!complete) return;
                }
                result = selector.Context.Kind switch {
                    "index" => PlayerChoiceResult.FromIndex(selector.Selected.Count == 0 ? -1 :
                        Array.IndexOf(selector.Cards, selector.Selected[0])),
                    "indexes" => PlayerChoiceResult.FromIndexes(selector.Selected.Select(card => Array.IndexOf(selector.Cards, card)).ToList()),
                    "deck" => PlayerChoiceResult.FromMutableDeckCards(selector.Selected),
                    _ => PlayerChoiceResult.FromMutableCombatCards(selector.Selected)
                };
            }
            else throw new InvalidOperationException("AI choice has no captured domain");
            AiSubmit(player, new PlayerChoiceMessage { choiceId = choiceId, result = result.ToNetData() });
            return;
        }
        switch (input.kind) {
            case "PlayCard":
                AiEnqueue(player, new PlayCardAction((CardModel)option.Option, (Creature?)option.Target)); break;
            case "UsePotion":
                AiEnqueue(player, new UsePotionAction((PotionModel)option.Option, (Creature?)option.Target, CombatManager.Instance.IsInProgress)); break;
            case "DiscardPotion":
                AiEnqueue(player, new DiscardPotionGameAction(player, (uint)input.slot_index!.Value,
                    CombatManager.Instance.IsInProgress)); break;
            case "EndTurn":
                AiEnqueue(player, new EndPlayerTurnAction(player, player.PlayerCombatState!.TurnNumber)); break;
            case "Move":
                AiEnqueue(player, new VoteForMapCoordAction(player, run!.MapLocation,
                    new MapVote { coord = ((MegaCrit.Sts2.Core.Map.MapPoint)option.Option).coord,
                        mapGenerationCount = manager.MapSelectionSynchronizer.MapGenerationCount })); break;
            case "EventChoice":
                if (option.Option is MegaCrit.Sts2.Core.Events.EventOption {
                    TextKey: "TRIAL.pages.REJECT.options.DOUBLE_DOWN" }) {
                    Godot.GD.Print("[HumanPlayRecorder] AI fallback reason=human-abandon-popup default=Trial.Accept");
                    input = input with { index = 0 }; // Native Accept path; an AI cannot confirm abandoning the human run.
                }
                if (manager.EventSynchronizer.IsShared)
                    AiSubmit(player, new VotedForSharedEventOptionMessage { optionIndex = (uint)input.index!.Value,
                        pageIndex = (uint)AccessTools.Field(typeof(EventSynchronizer), "_pageIndex").GetValue(manager.EventSynchronizer)!,
                        location = location });
                else AiSubmit(player, new OptionIndexChosenMessage { type = OptionIndexType.Event,
                    optionIndex = (uint)input.index!.Value, location = location });
                break;
            case "RestOption":
                AiSubmit(player, new OptionIndexChosenMessage { type = OptionIndexType.RestSite,
                    optionIndex = (uint)input.index!.Value, location = location }); break;
            case "OpenReward": case "Collect": case "PickPotion": case "PickRelicReward": case "PickSpecialCard":
                if (run!.CurrentRoom is TreasureRoom && input.kind == "PickRelicReward") {
                    int round = TreasureRound(manager.TreasureRoomRelicSynchronizer);
                    aiRoomInputs.Add((player, run.CurrentRoom, "treasure_vote:" + round));
                    AiEnqueue(player, new PickRelicAction(player, input.reward_index, round));
                }
                else {
                    var set = aiRewardSets[player].Last();
                    AiSubmit(player, new RewardSelectedMessage { setId = set.Id,
                        rewardIndex = input.reward_index!.Value, location = location });
                }
                break;
            case "SkipRewards":
                if (aiRewardSets[player].Last().DisallowSkipping)
                    throw new InvalidOperationException("AI cannot skip mandatory rewards");
                AiSubmit(player, new RewardSetSkippedMessage { setId = aiRewardSets[player].Last().Id, location = location }); break;
            case "BuyCard": case "BuyRelic": case "BuyPotion": case "RemoveCard":
                AiBuy(player, option); break;
            case "LeaveShop":
                aiRoomInputs.Add((player, run!.CurrentRoom!, "shop_done")); break;
            default: throw new InvalidOperationException("AI_INPUT_UNSUPPORTED: " + input.kind);
        }
    }

    static void AiProtocolAction(GameAction action)
    {
        if (!MultiplayerAi.HostsAi || MultiplayerAi.IsAi(action.OwnerId) || run is null) return;
        // These are protocol acknowledgements, not policy choices.
        if (action is ReadyToBeginEnemyTurnAction)
            foreach (var player in run.Players.Where(p => MultiplayerAi.IsAi(p.NetId)))
                AiEnqueue(player, new ReadyToBeginEnemyTurnAction(player));
        if (action is VoteToMoveToNextActAction vote) aiPendingAct = vote.CurrentActIndex;
    }
    static void AiTreasureOpened()
    {
        if (!MultiplayerAi.HostsAi || run?.CurrentRoom is not TreasureRoom room) return;
        foreach (var player in run.Players.Where(player => MultiplayerAi.IsAi(player.NetId)))
            if (aiRoomInputs.Add((player, room, "treasure_open")))
                AiSubmit(player, new TreasureChestOpenedMessage {
                    Location = RunManager.Instance.RunLocationTargetedBuffer.CurrentLocation
                });
    }
    static void AiProtocolFrame()
    {
        if (!MultiplayerAi.HostsAi || run is null || aiPendingAct is not { } act) return;
        foreach (var player in run.Players.Where(p => MultiplayerAi.IsAi(p.NetId))) {
            if (aiWaitingChoices.ContainsKey(player) || aiBusy.TryGetValue(player, out var busy) && !busy.IsCompleted ||
                aiRewardSets.TryGetValue(player, out var sets) &&
                sets.Any(set => !RunManager.Instance.RewardsSetSynchronizer.IsRewardsSetCompleted(set))) continue;
            if (aiActVotes.Add((player.NetId, act))) AiEnqueue(player, new VoteToMoveToNextActAction(player, act));
        }
    }

    static void AiBuy(Player player, AiAdvisor.LiveOption option)
    {
        var inventory = RunManager.Instance.MerchantSynchronizer.GetInventoryFor(player);
        var entries = inventory.AllEntries.ToArray();
        int index = Array.FindIndex(entries, entry => entry switch {
            MerchantCardEntry card => ReferenceEquals(card.CreationResult?.Card, option.Option),
            MerchantRelicEntry relic => ReferenceEquals(relic.Model, option.Option),
            MerchantPotionEntry potion => ReferenceEquals(potion.Model, option.Option),
            _ => ReferenceEquals(entry, option.Option)
        });
        if (index < 0) throw new InvalidOperationException("AI merchant entry is stale");
        var message = new AiShopPurchaseMessage { playerId = player.NetId, entryIndex = index,
            price = entries[index].Cost, location = RunManager.Instance.RunLocationTargetedBuffer.CurrentLocation };
        if (RunManager.Instance.NetService is INetHostGameService host)
        {
            // Allowed send (offline gate boundary, tests/PackagingCheck/OfflineGate.cs): the game's own
            // multiplayer service, to the players in this game session only; never any other host or URL.
            foreach (var peer in HumanPeers(host).Where(peer => RecorderPeer(host, peer)))
                host.SendMessage(message, peer);
        }
        AiPurchaseMessage(message, RunManager.Instance.NetService.NetId);
    }
    static IEnumerable<ulong> HumanPeers(INetHostGameService host) =>
        run!.Players.Select(p => p.NetId).Where(id => id != host.NetId && !MultiplayerAi.IsAi(id));
    static bool RecorderPeer(INetHostGameService host, ulong peer) =>
        host.GetVersionInfoForPeer(peer)?.otherMods?.Contains(NetworkModName, StringComparer.Ordinal) == true;
    // Peers without this mod never get AiShopPurchaseMessage. They learn an AI seat's merchant
    // results the way they learn a human's: the game's own sync messages, sent by that seat.
    static void AiTellVanillaPeers<T>(T message, Player player) where T : INetMessage
    {
        if (RunManager.Instance.NetService is NetHostGameService host)
            TellVanillaPeers(host, HumanPeers(host), message, player.NetId);
    }
    internal static void TellVanillaPeers<T>(NetHostGameService host, IEnumerable<ulong> peers, T message, ulong sender)
        where T : INetMessage
    {
        var send = HostSendAs.Method.MakeGenericMethod(typeof(T));
        // Allowed send (offline gate boundary): the game's SendMessageToClientInternal, this session's players only.
        foreach (var peer in peers.Where(peer => !RecorderPeer(host, peer)))
            send.Invoke(host, [message, peer, message.Mode.ToChannelId(), (ulong?)sender]);
    }
    static bool AiPurchaseReward(RewardObtainedMessage message) => AiForwardPurchaseSync(message);
    static bool AiPurchaseGold(GoldLostMessage message) => AiForwardPurchaseSync(message);
    static bool AiForwardPurchaseSync<T>(T message) where T : INetMessage
    {
        if (aiPurchasePlayer.Value is not { } player) return true;
        AiTellVanillaPeers(message, player);
        return false;
    }
    static void AiPurchaseMessage(AiShopPurchaseMessage message, ulong senderId)
    {
        var manager = RunManager.Instance;
        if (manager.NetService.Type == NetGameType.Host && senderId != manager.NetService.NetId) return;
        if (manager.NetService is INetClientGameService client && senderId != client.NetClient?.HostNetId) return;
        if (!message.location.Equals(manager.RunLocationTargetedBuffer.CurrentLocation)) return;
        var state = manager.DebugOnlyGetState();
        var player = state?.Players.FirstOrDefault(p => p.NetId == message.playerId && MultiplayerAi.IsAi(p.NetId));
        if (state?.CurrentRoom is not MerchantRoom merchant || player is null) return;
        var inventory = manager.MerchantSynchronizer.GetInventoryFor(player);
        var entries = inventory.AllEntries.ToArray();
        if (message.entryIndex < 0 || message.entryIndex >= entries.Length ||
            !entries[message.entryIndex].IsStocked || !entries[message.entryIndex].EnoughGold ||
            entries[message.entryIndex].Cost != message.price)
            throw new InvalidDataException("AI_MERCHANT_DOMAIN_MISMATCH");
        // 0.113 merchant purchases send no result syncs: every peer replays the purchase from the buyer's
        // MerchantEntryPurchasedMessage (MerchantSynchronizer.PurchaseLocalEntry), so vanilla peers get it from the AI seat.
        AiTellVanillaPeers(new MerchantEntryPurchasedMessage {
            Location = manager.RunLocationTargetedBuffer.CurrentLocation, id = entries[message.entryIndex].Id!.Value
        }, player);
        aiBusy[player] = AiTrack(AiPurchase(player, inventory, entries[message.entryIndex]));
        MarkAdvisorDirty();
    }
    static async Task AiPurchase(Player player, MerchantInventory inventory, MerchantEntry entry)
    {
        var previous = aiPurchasePlayer.Value;
        aiPurchasePlayer.Value = player;
        try {
            await entry.OnTryPurchaseUnsynchronized(inventory);
        }
        finally { aiPurchasePlayer.Value = previous; }
    }
    // On the host the sync message is built and then routed to vanilla peers only; mod peers
    // replay the whole purchase from AiShopPurchaseMessage.
    static bool AiPurchaseSync() => aiPurchasePlayer.Value is null || RunManager.Instance.NetService is NetHostGameService;
}
