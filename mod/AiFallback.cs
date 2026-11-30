using System.Diagnostics;
using System.Reflection;
using HarmonyLib;
using HumanPlayRecorder.Ai;
using MegaCrit.Sts2.Core.Commands;
using MegaCrit.Sts2.Core.Entities.Models;
using MegaCrit.Sts2.Core.Entities.Multiplayer;
using MegaCrit.Sts2.Core.Entities.Players;
using MegaCrit.Sts2.Core.Entities.RestSite;
using MegaCrit.Sts2.Core.GameActions;
using MegaCrit.Sts2.Core.GameActions.Multiplayer;
using MegaCrit.Sts2.Core.Models;
using MegaCrit.Sts2.Core.Multiplayer.Game;
using MegaCrit.Sts2.Core.Multiplayer.Messages.Game;
using MegaCrit.Sts2.Core.Multiplayer.Messages.Game.Sync;
using MegaCrit.Sts2.Core.Multiplayer.Serialization;
using MegaCrit.Sts2.Core.Rewards;
using MegaCrit.Sts2.Core.Rooms;
using MegaCrit.Sts2.Core.Runs;

namespace HumanPlayRecorder;

public static partial class RecorderMod
{
    internal static Task<byte[]> PreloadAiPolicy(CancellationToken token) =>
        !GameBuild.PolicyEnabled ? Task.FromException<byte[]>(new InvalidOperationException("POLICY_RETRAINING_REQUIRED")) :
        Task.Run(() => PolicyCache.Load(PolicyDirectory, GameBuild.PolicyTag, token), token);
    static readonly AiFallbackDeadline aiFallbackDeadline = new();
    internal const double AiFallbackSeconds = 5;
    // An AI seat whose advice arrived in time acts at least this long before its fallback fires.
    internal const double AiActMarginSeconds = .75;
    static long AiFallbackDelay => (long)(Stopwatch.Frequency * AiFallbackSeconds);
    static readonly Dictionary<Reward, Task<bool>> aiRewardOutcomes = new();
    internal static bool AiRewardFailed(Reward reward) =>
        aiRewardOutcomes.TryGetValue(reward, out var outcome) && outcome.IsCompleted &&
        (!outcome.IsCompletedSuccessfully || !outcome.Result);
    static bool AiHasRewards(Player player) => aiRewardSets.GetValueOrDefault(player, []).Any(set =>
        !RunManager.Instance.RewardsSetSynchronizer.IsRewardsSetCompleted(set));
    static RewardsSet? AiCurrentRewards(Player player) =>
        aiRewardSets.GetValueOrDefault(player, []).LastOrDefault(set =>
            !RunManager.Instance.RewardsSetSynchronizer.IsRewardsSetCompleted(set));
    // The set a reward belongs to, which decides whether that reward may be skipped.
    static RewardsSet? AiRewardSetOf(Player player, Reward reward) =>
        aiRewardSets.GetValueOrDefault(player, []).LastOrDefault(set => set.Rewards.Contains(reward));
    static bool AiRewardSelecting(RewardsSet set) =>
        set.Rewards.Any(reward => aiRewardInFlight.TryGetValue(reward, out var task) && !task.IsCompleted);
    internal static INetMessage? AiRewardDefault(RewardsSet set, RunLocation location)
    {
        // The native reward selection protocol is polymorphic: no policy DTO or
        // reward-type switch is needed, including for future/custom rewards.
        int index = set.Rewards.FindIndex(reward => !reward.SuccessfullySelected);
        if (index >= 0 && AiRewardFailed(set.Rewards[index])) {
            if (!set.DisallowSkipping)
                return new RewardSetSkippedMessage { setId = set.Id, location = location };
            // A full belt is a recoverable failure. Retry only after the normal
            // discard action has actually changed it, never while still full.
            if (set.Rewards[index] is PotionReward && set.Player.HasOpenPotionSlots)
                return new RewardSelectedMessage { setId = set.Id, rewardIndex = index, location = location };
            // A mandatory non-potion reward has no legal skip. Its retry is not
            // unchanged: nested card choices now take the first card instead of
            // the cancellation that made the earlier attempt return false.
            if (set.Rewards[index] is not PotionReward)
                return new RewardSelectedMessage { setId = set.Id, rewardIndex = index, location = location };
        }
        if (index >= 0 && set.Rewards[index] is PotionReward && !set.Player.HasOpenPotionSlots) {
            if (!set.DisallowSkipping)
                return new RewardSetSkippedMessage { setId = set.Id, location = location };
            int slot = set.Player.PotionSlots.ToList().FindIndex(potion => potion is not null);
            if (slot < 0 || !set.Player.CanUseOrRemovePotions) return null;
            return new RequestEnqueueActionMessage {
                action = new DiscardPotionGameAction(set.Player, (uint)slot,
                    MegaCrit.Sts2.Core.Combat.CombatManager.Instance.IsInProgress).ToNetAction(),
                location = location
            };
        }
        return index < 0 ? null : new RewardSelectedMessage {
            setId = set.Id, rewardIndex = index, location = location
        };
    }
    internal static void AiIsolateFallback<T>(IEnumerable<T> seats, Action<T> act, Action<T, Exception> failed)
    {
        foreach (var seat in seats)
            try { act(seat); }
            catch (Exception error) { failed(seat, error); }
    }

    // A seat's fallback that keeps throwing is tried three times a second apart; a seat whose pending wait has not
    // moved for twice the fallback delay (its regular fallback had its turn) takes its final default.
    internal const int AiFallbackAttempts = 3;
    internal const double AiStallSeconds = 2 * AiFallbackSeconds;
    static readonly AiFallbackEscalation aiFallbackEscalation =
        new(AiFallbackAttempts, Stopwatch.Frequency, (long)(Stopwatch.Frequency * AiStallSeconds));
    // The latest open choice of each human player: reserved (every native choice reserves its id first, the host's
    // own and a remote player's alike) and not yet answered (SyncLocalChoice, or the remote waiter completing).
    static readonly Dictionary<Player, uint> aiHumanChoices = new();
    static bool aiLastResortTaken;

    /// <summary>The game's own "nothing chosen" for a choice of this type: an empty result (an index of -1/null, no
    /// cards, no player), which every native consumer takes as a skip.</summary>
    internal static PlayerChoiceResult AiChoiceSkip(PlayerChoiceType read) => read switch {
        PlayerChoiceType.Index => PlayerChoiceResult.FromIndex(null),
        PlayerChoiceType.Player => PlayerChoiceResult.FromPlayerId(null),
        _ => PlayerChoiceResult.FromCards([], read),
    };

    /// <summary>Every method of the game that waits for a remote choice, async and iterator bodies included.</summary>
    internal static MethodBase[] AiChoiceWaiters()
    {
        var wait = AccessTools.Method(typeof(PlayerChoiceSynchronizer), nameof(PlayerChoiceSynchronizer.WaitForRemoteChoice));
        // Inside its own assembly a call names the method by its definition token: bodies without those bytes are
        // skipped before the slower decoding (CalledMethods) of the rest.
        var token = BitConverter.GetBytes(wait.MetadataToken);
        return typeof(PlayerChoiceSynchronizer).Assembly.GetTypes()
            .SelectMany(type => type.GetMethods(BindingFlags.Instance | BindingFlags.Static | BindingFlags.Public |
                BindingFlags.NonPublic | BindingFlags.DeclaredOnly))
            .Where(method => method.GetMethodBody()?.GetILAsByteArray() is { } il && il.AsSpan().IndexOf(token) >= 0 &&
                GameDependencies.CalledMethods(method).Contains(wait))
            .ToArray();
    }
    /// <summary>Routes each waiter's call to WaitForRemoteChoice through AiTaggedWait with the one type it reads. A
    /// waiter that reads none or several, or that Harmony cannot patch (an open generic), is left alone; its seat
    /// gets the command's own default, then the last resort.</summary>
    internal static void AiTagWaiters(GamePatcher harmony, IEnumerable<MethodBase> waiters)
    {
        foreach (var waiter in waiters.Where(waiter => !waiter.ContainsGenericParameters && AiConsumedChoiceType(waiter) is not null))
            harmony.Patch(waiter, transpiler: new HarmonyMethod(typeof(RecorderMod), nameof(AiTagWait)));
    }
    /// <summary>True for a waiter of the card reward's own selection (its OnSelect body, nested in CardReward).</summary>
    internal static bool AiCardRewardWaiter(MethodBase waiter)
    {
        for (var type = waiter.DeclaringType; type is not null; type = type.DeclaringType)
            if (typeof(CardReward).IsAssignableFrom(type)) return true;
        return false;
    }
    static List<CodeInstruction> AiTagWait(IEnumerable<CodeInstruction> instructions, MethodBase original)
    {
        var read = AiConsumedChoiceType(original) ?? throw new InvalidOperationException("no single choice type read");
        int cardReward = AiCardRewardWaiter(original) ? 1 : 0;
        var wait = AccessTools.Method(typeof(PlayerChoiceSynchronizer), nameof(PlayerChoiceSynchronizer.WaitForRemoteChoice));
        var tagged = AccessTools.Method(typeof(RecorderMod), nameof(AiTaggedWait));
        var code = new List<CodeInstruction>();
        foreach (var instruction in instructions) {
            if (!instruction.Calls(wait)) { code.Add(instruction); continue; }
            code.Add(new CodeInstruction(System.Reflection.Emit.OpCodes.Ldc_I4, (int)read).MoveLabelsFrom(instruction).MoveBlocksFrom(instruction));
            code.Add(new CodeInstruction(System.Reflection.Emit.OpCodes.Ldc_I4, cardReward));
            code.Add(new CodeInstruction(System.Reflection.Emit.OpCodes.Call, tagged));
        }
        return code.Any(instruction => instruction.Calls(tagged)) ? code
            : throw new InvalidOperationException("no WaitForRemoteChoice call to tag");
    }
    /// <summary>Stands in for a tagged game waiter's call. The skip, and for a card reward's own wait that reward, are
    /// recorded only on the wait this call began (the one AiWaitForChoice opened for this choice id), so a wait that
    /// other code starts in between never gets them.</summary>
    static Task<PlayerChoiceResult> AiTaggedWait(PlayerChoiceSynchronizer choices, Player player, uint choiceId,
        PlayerChoiceType read, bool cardReward)
    {
        var waiting = choices.WaitForRemoteChoice(player, choiceId);
        if (aiWaitingChoices.TryGetValue(player, out var open) && open.FindLast(choice => choice.Id == choiceId) is { } began) {
            began.Skip = AiChoiceSkip(read);
            if (cardReward) began.Reward = AiOpenCardReward(player);
        }
        return waiting;
    }
    static readonly Dictionary<MethodBase, PlayerChoiceType?> aiConsumedTypes = new();
    /// <summary>The one player-choice type a method reads from a PlayerChoiceResult (AsIndex, AsDeckCards,
    /// AsPlayerId...); null when it reads none, several, or one chosen at run time (AsCards).</summary>
    internal static PlayerChoiceType? AiConsumedChoiceType(MethodBase method)
    {
        if (aiConsumedTypes.TryGetValue(method, out var known)) return known;
        var read = GameDependencies.CalledMethods(method)
            .Where(called => called.DeclaringType == typeof(PlayerChoiceResult) && called.Name.StartsWith("As", StringComparison.Ordinal))
            .Select(called => called.Name switch {
                "AsIndex" or "AsIndexOrNull" or "AsIndexes" => PlayerChoiceType.Index,
                "AsCombatCards" => PlayerChoiceType.CombatCard,
                "AsDeckCards" => PlayerChoiceType.DeckCard,
                "AsPlayerId" => PlayerChoiceType.Player,
                "AsCanonicalCard" or "AsCanonicalCards" => PlayerChoiceType.CanonicalCard,
                "AsMutableCard" or "AsMutableCards" => PlayerChoiceType.MutableCard,
                _ => PlayerChoiceType.None,
            }).Distinct().ToArray();
        return aiConsumedTypes[method] = read is [var only] && only != PlayerChoiceType.None ? only : null;
    }

    // The most robust answer to a pending choice: the typed skip needs no game state; the command's own default
    // (AiNativeDefault) is the next best. Both are the seat's newest unanswered wait's own.
    /// <summary>The timed fallback's answer to the seat's newest wait, from that wait's own context: its card reward's
    /// default, else its command's default, else its typed skip.</summary>
    internal static PlayerChoiceResult? AiChoiceDefault(Player player) => AiPendingChoice(player) switch {
        null => null,
        { Reward: { } reward } => AiCardRewardDefault(player, reward),
        var waiting => waiting.Native is { } native ? native() : waiting.Skip,
    };
    internal static PlayerChoiceResult? AiFinalChoice(Player player) =>
        AiPendingChoice(player) is { } choice ? choice.Skip ?? choice.Native?.Invoke() : null;

    /// <summary>What the seat does when its fallback keeps failing: only native messages built from what the
    /// game waits for. Null when there is nothing this simple to send.</summary>
    internal static Action? AiFinalDefault(Player player)
    {
        var location = RunManager.Instance.RunLocationTargetedBuffer.CurrentLocation;
        if (AiPendingChoice(player) is { Id: var choice })
            return AiFinalChoice(player) is { } result
                ? () => AiSubmit(player, new PlayerChoiceMessage { choiceId = choice, result = result.ToNetData() })
                : null;
        if (AiCurrentRewards(player) is { } set)
            return set.DisallowSkipping
                ? AiRewardDefault(set, location) is { } take ? () => AiSubmit(player, take) : null
                : () => AiSubmit(player, new RewardSetSkippedMessage { setId = set.Id, location = location });
        if (AiTurnOpen(player) is not null && player.PlayerCombatState is { } combat)
            return () => AiEnqueue(player, new EndPlayerTurnAction(player, combat.TurnNumber));
        if (AiRestSiteOpen(player))
            return () => AiSubmit(player, new RestSiteSkippedMessage { Location = location });
        // The least harmful option the seat can read on its screen (an event, a treasure, a shop), else the votes
        // that leave the act or the room, whatever the room.
        AiAdvisor.LiveOption? option = null;
        try { option = AiLeastHarm.Choose(AiOptions(player)); }
        catch (Exception error) { Godot.GD.Print("[HumanPlayRecorder] AI final default: no options: " + error.GetType().Name); }
        if (option is not null) return () => AiExecute(player, option);
        if (AiActVoteOpen(player))
            return () => AiEnqueue(player, new VoteToMoveToNextActAction(player, run!.CurrentActIndex));
        if (AiRoomExitOwed(player) is { } vote)
            return () => AiEnqueue(player, new VoteForMapCoordAction(player, run!.MapLocation, vote));
        return null;
    }

    /// <summary>The last resort when an AI seat can neither act nor take a default: the host leaves the
    /// multiplayer session exactly as the pause menu's Disconnect does (NetService.Disconnect(NetError.Quit)), so
    /// every player returns to the main menu and the run stays saved at its last room instead of waiting forever.</summary>
    static void AiLastResort(Player player, string reason)
    {
        if (aiLastResortTaken) return;
        aiLastResortTaken = true;
        Godot.GD.Print($"[HumanPlayRecorder] AI last resort seat={run?.GetPlayerSlotIndex(player)}: {reason}; " +
            "leaving the multiplayer session (the run stays saved at its last room)");
        try {
            Godot.Callable.From(() => FirstLaunchNotice.ShowShortNote(Settings.UiText.Get("ai_teammate_stuck_title"),
                Settings.UiText.Get("ai_teammate_stuck_body"))).CallDeferred();
        } catch (Exception error) { Godot.GD.Print("[HumanPlayRecorder] AI last resort notice failed: " + error.GetType().Name); }
        RunManager.Instance.NetService.Disconnect(MegaCrit.Sts2.Core.Entities.Multiplayer.NetError.Quit);
    }

    static void InstallAiFallback(GamePatcher harmony)
    {
        harmony.Patch(AccessTools.Method(typeof(RelicSelectCmd), nameof(RelicSelectCmd.FromChooseARelicScreen)),
            prefix: new HarmonyMethod(typeof(RecorderMod), nameof(AiRelicDefault)),
            finalizer: new HarmonyMethod(typeof(RecorderMod), nameof(AiStageEnd)));
        harmony.Patch(AccessTools.Method(typeof(MendRestSiteOption), nameof(MendRestSiteOption.OnSelect)),
            prefix: new HarmonyMethod(typeof(RecorderMod), nameof(AiMendDefault)),
            finalizer: new HarmonyMethod(typeof(RecorderMod), nameof(AiStageEnd)));
    }
    static void AiRelicDefault(Player player, IReadOnlyList<RelicModel> relics)
    {
        var staged = AiStageBegin();
        if (!AiOwned(player)) return;
        AiStageFor(staged, player);
        staged.Native = () => PlayerChoiceResult.FromIndex(relics.Count > 0 ? 0 : -1);
    }
    static void AiMendDefault(MendRestSiteOption __instance)
    {
        var staged = AiStageBegin();
        var player = (Player)AccessTools.Property(typeof(RestSiteOption), "Owner").GetValue(__instance)!;
        if (!AiOwned(player)) return;
        AiStageFor(staged, player);
        // The seats Mend can heal (sim run/mp/rest_site.rs: every other living seat); the policy picks one of them.
        staged.MendTargets = player.RunState.Players.Where(other => other != player && other.Creature.IsAlive).ToArray();
        staged.Native = () => PlayerChoiceResult.FromPlayerId(
            player.RunState.Players.FirstOrDefault(other => other != player && other.Creature.IsAlive)?.NetId);
    }
    /// <summary>A selection's default: none when the screen can be cancelled, else its minimum by the least-harm
    /// rule (AiLeastHarm.Pick).</summary>
    internal static PlayerChoiceResult AiDefaultSelector(CardModel[] cards, string kind,
        MegaCrit.Sts2.Core.CardSelection.CardSelectorPrefs prefs, bool? losesCards = null)
    {
        var selected = AiLeastHarm.Pick(cards, prefs.Cancelable ? 0 : prefs.MinSelect,
            losesCards ?? AiLeastHarm.SelectionLosesCards(null, prefs));
        return kind switch {
            "index" => PlayerChoiceResult.FromIndex(selected.Length == 0 ? -1 : Array.IndexOf(cards, selected[0])),
            "indexes" => PlayerChoiceResult.FromIndexes(selected.Select(card => Array.IndexOf(cards, card)).Order().ToList()),
            "deck" => PlayerChoiceResult.FromMutableDeckCards(selected),
            _ => PlayerChoiceResult.FromMutableCombatCards(selected)
        };
    }
    static void AiFallbackFrame()
    {
        if (!MultiplayerAi.HostsAi || run is null) return;
#if DEBUG
        AiDebugLastResortTrigger(DataDirectory, run.Players, AiLastResort);
#endif
        long now = Stopwatch.GetTimestamp();
        bool held = AiHumanHolds();
        foreach (var player in run.Players.Where(player => MultiplayerAi.IsAi(player.NetId)).ToArray())
            if (aiFallbackEscalation.Run(player, AiSeatPending(player), held, now, () => AiFallbackSeat(player, now),
                () => AiFinalDefault(player), reason => AiLastResort(player, reason)) is { } failure)
                Godot.GD.Print($"[HumanPlayRecorder] AI fallback seat={run?.GetPlayerSlotIndex(player)} {failure}");
    }

#if DEBUG
    /// <summary>Debug builds only, for the live check of the last resort: creating this file in the mod's data folder
    /// (%LOCALAPPDATA%\HumanPlayRecorder) while hosting AI seats makes the next frame take the last resort for the
    /// first AI seat, once per file. Compiled out of Release; PackagingCheck refuses a release DLL that has it.</summary>
    internal const string AiDebugLastResortFile = "debug-force-ai-last-resort";
    internal static void AiDebugLastResortTrigger(string directory, IReadOnlyList<Player> players, Action<Player, string> lastResort)
    {
        string path = Path.Combine(directory, AiDebugLastResortFile);
        if (!File.Exists(path)) return;
        try { File.Delete(path); }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException) { return; }
        if (players.FirstOrDefault(player => MultiplayerAi.IsAi(player.NetId)) is { } seat) lastResort(seat, "debug trigger");
        else Godot.GD.Print("[HumanPlayRecorder] debug last-resort trigger ignored: no AI seat");
    }
#endif

    /// <summary>What the game waits for from this AI seat, with the state that changes as the seat moves on (the
    /// pending wait AiFallbackEscalation watches); null when the game waits for no input of this seat.</summary>
    internal static object? AiSeatPending(Player player) =>
        AiPendingChoice(player) is { Id: var choice } ? ("choice", choice) : AiOwedInput(player);

    /// <summary>True while the game still waits for input from any human player (AiHumanOwes). Every AI seat's
    /// escalation clock then stands still, whatever the seat waits on.</summary>
    internal static bool AiHumanHolds() =>
        run!.Players.Any(player => !MultiplayerAi.IsAi(player.NetId) && AiHumanOwes(player) is not null);

    /// <summary>The input the game still waits for from a human, read from the game's own per-player state whatever
    /// the room: an open choice (every choice screen reserves its id first); an action of theirs executing; an
    /// unended combat turn; outside combat, their event unfinished or their vote missing in a shared one, their rest
    /// site open, their treasure vote missing, their vote for the next act missing once someone cast one, or an
    /// input screen open without having voted for the next room or act (rewards, card selection, shared relic
    /// picking, the map). Anything else a human does (shopping, reading the deck, settings, the pause menu) holds
    /// nothing. Null when the game waits for nothing from them.</summary>
    internal static string? AiHumanOwes(Player player)
    {
        var manager = RunManager.Instance;
        if (aiHumanChoices.ContainsKey(player)) return "choice";
        if (manager.ActionExecutor.CurrentlyRunningAction is { State: MegaCrit.Sts2.Core.Entities.Actions.GameActionState.Executing } action &&
            action.OwnerId == player.NetId) return "action";
        if (AiTurnOpen(player) is not null) return "turn";
        // An event waits through its own combat; a human who ended the turn owes nothing in it.
        if (MegaCrit.Sts2.Core.Combat.CombatManager.Instance.IsInProgress) return null;
        if (AiOpenEvent(player) is not null) return "event";
        if (AiRestSiteOpen(player)) return "rest site";
        if (AiTreasureVoteOpen(player)) return "treasure vote";
        if (AiActVoteOpen(player)) return "next act vote";
        if (AiActVoted(player) || manager.MapSelectionSynchronizer.GetVote(player).HasValue) return null;
        return manager.InputSynchronizer.GetScreenType(player.NetId) is
            NetScreenType.Rewards or NetScreenType.CardSelection or NetScreenType.SharedRelicPicking or NetScreenType.Map
            ? "screen" : null;
    }

    /// <summary>The player's combat turn while they can still play it, keyed by what every play changes.</summary>
    static object? AiTurnOpen(Player player) =>
        MegaCrit.Sts2.Core.Combat.CombatManager.Instance.IsInProgress &&
        player.Creature.CombatState is { CurrentSide: MegaCrit.Sts2.Core.Combat.CombatSide.Player } combatState &&
        player.PlayerCombatState is { } combat && combat.Phase.ToString() == "Play" &&
        !MegaCrit.Sts2.Core.Combat.CombatManager.Instance.IsPlayerReadyToEndTurn(player)
            ? ("turn", combatState, combat.TurnNumber, combat.Energy, combat.Hand.Cards.Count, combat.DrawPile.Cards.Count,
                combat.DiscardPile.Cards.Count, combat.ExhaustPile.Cards.Count, player.Potions.Count())
            : null;
    /// <summary>The player's event while it waits for them: not finished and, in a shared event, without their vote.</summary>
    static EventModel? AiOpenEvent(Player player)
    {
        var events = RunManager.Instance.EventSynchronizer;
        int seat = run!.GetPlayerSlotIndex(player);
        if (seat < 0 || seat >= events.Events.Count || events.Events[seat] is not { IsFinished: false } model) return null;
        return events.IsShared && events.GetPlayerVote(player).HasValue ? null : model;
    }
    static bool AiTreasureVoteOpen(Player player) =>
        RunManager.Instance.TreasureRoomRelicSynchronizer is { CurrentRelics: not null } treasure &&
        !treasure.GetPlayerVote(player).voteReceived;
    static bool AiActVoted(Player player) =>
        ActChangeVotes.Ready(RunManager.Instance.ActChangeSynchronizer) is var ready &&
        run!.GetPlayerSlotIndex(player) is var seat && seat >= 0 && seat < ready.Count && ready[seat];
    /// <summary>Someone voted to move to the next act and this player has not.</summary>
    static bool AiActVoteOpen(Player player) =>
        !AiActVoted(player) && ActChangeVotes.Ready(RunManager.Instance.ActChangeSynchronizer).Contains(true);
    static class ActChangeVotes
    {
        internal static readonly AccessTools.FieldRef<ActChangeSynchronizer, List<bool>> Ready =
            AccessTools.FieldRefAccess<ActChangeSynchronizer, List<bool>>("_readyPlayers");
    }

    /// <summary>The input the game still waits for from this seat besides an awaited choice (AiReadOwedInput). In a
    /// room whose runtime class or room type the seat readiness does not classify (AiUnclassifiedRoom), such as a
    /// room another mod adds, the seat always owes input, so its escalation runs there unless a human holds the run.</summary>
    static object? AiOwedInput(Player player)
    {
        if (run is not { } state || RunManager.Instance.NetService.IsGameLoading) return null;
        var owed = AiReadOwedInput(player, state);
        return state.CurrentRoom is { } room && AiUnclassifiedRoom(room) is { } name ? ("unclassified room", room, name, owed) : owed;
    }

    static readonly HashSet<string> aiUnclassifiedRoomsLogged = new();
    /// <summary>The room's runtime class, else its room type, when AiRoomClasses or AiRoomTypes does not classify it;
    /// null for a classified room. The start-up guard sees only the game's own rooms, so this catches the rest when
    /// the run is in them. Each one is logged once per session.</summary>
    internal static string? AiUnclassifiedRoom(AbstractRoom room)
    {
        var type = room.GetType();
        string? name = !AiRoomClasses.ContainsKey(type) ? type.FullName ?? type.Name
            : !AiRoomTypes.ContainsKey(room.RoomType.ToString()) ? "RoomType." + room.RoomType : null;
        if (name is not null && aiUnclassifiedRoomsLogged.Add(name))
            Godot.GD.Print($"[HumanPlayRecorder] AI seat readiness does not classify the room {name}; every AI seat " +
                "owes input there, so its escalation runs");
        return name;
    }

    /// <summary>The input the game waits for from this seat besides an awaited choice, read from the game's
    /// per-player state whatever the room, keyed by what changes when the seat progresses: its open reward set, its
    /// combat turn, its event, rest site, treasure vote or next-act vote, its shop, and in any room, known or not,
    /// its vote for the next room once every human cast theirs. An action of the seat that never finishes leaves
    /// this unchanged, as does a screen the mod cannot read, so the escalation still runs.</summary>
    static object? AiReadOwedInput(Player player, RunState state)
    {
        var manager = RunManager.Instance;
        if (AiCurrentRewards(player) is { } set)
            return ("rewards", set, set.Rewards.Count(reward => reward.SuccessfullySelected), player.Potions.Count());
        if (AiTurnOpen(player) is { } turn) return turn;
        if (MegaCrit.Sts2.Core.Combat.CombatManager.Instance.IsInProgress) return null;
        if (AiOpenEvent(player) is { } model)
            return ("event", model, string.Join("\n", model.CurrentOptions.Select(option => option.TextKey)));
        if (AiRestSiteOpen(player))
            return ("rest", state.CurrentRoom, manager.RestSiteSynchronizer.GetChosenOptionIndex(player.NetId),
                player.Creature.CurrentHp, player.Deck.Cards.Count);
        if (AiTreasureVoteOpen(player)) return ("treasure", manager.TreasureRoomRelicSynchronizer.CurrentRelics);
        if (AiActVoteOpen(player)) return ("next act", state.CurrentActIndex);
        if (state.CurrentRoom is MerchantRoom merchant && !aiRoomInputs.Contains((player, merchant, "shop_done")))
            return ("shop", merchant, player.Gold, player.Deck.Cards.Count, player.Potions.Count(), player.Relics.Count);
        if (AiRoomExitOwed(player) is not null) return ("exit", state.MapLocation, state.CurrentRoom);
        return null;
    }

    /// <summary>The humans' vote when every human voted for the next room and this seat has not: the run then waits
    /// on this seat to leave whatever room it is in. Null otherwise.</summary>
    internal static MapVote? AiRoomExitOwed(Player player)
    {
        var map = RunManager.Instance.MapSelectionSynchronizer;
        if (map.GetVote(player).HasValue) return null;
        var votes = run!.Players.Where(other => !MultiplayerAi.IsAi(other.NetId)).Select(map.GetVote).ToArray();
        return votes.All(vote => vote.HasValue) ? votes.FirstOrDefault() : null;
    }

    /// <summary>Every synchronizer the run manager exposes and how the AI seat's readiness reads it. A build that
    /// adds one may wait for input the escalation cannot see, so AI teammates stay off there until it is
    /// classified here (InstallAiTeammates).</summary>
    internal static readonly IReadOnlyDictionary<string, string> AiSynchronizers = new Dictionary<string, string> {
        ["PlayerChoiceSynchronizer"] = "awaited and reserved choices",
        ["ActionQueueSynchronizer"] = "actions and combat turns (CombatManager)",
        ["MapSelectionSynchronizer"] = "votes for the next room",
        ["ActChangeSynchronizer"] = "votes for the next act",
        ["EventSynchronizer"] = "events and shared-event votes",
        ["RewardsSetSynchronizer"] = "reward sets",
        ["RestSiteSynchronizer"] = "rest sites",
        ["TreasureRoomRelicSynchronizer"] = "treasure votes",
        ["PeerInputSynchronizer"] = "input screens",
        ["CombatStateSynchronizer"] = "no player input: combat start state",
        ["RewardSynchronizer"] = "no player input: relays reward results",
        ["MerchantSynchronizer"] = "no player input: purchases; leaving is a vote for the next room",
        ["OneOffSynchronizer"] = "no player input: chest and crystal sphere results",
        ["FlavorSynchronizer"] = "no player input: pings",
    };
    internal static string[] AiUnclassifiedSynchronizers(Type manager) =>
        manager.GetProperties(BindingFlags.Public | BindingFlags.Instance)
            .Select(property => property.PropertyType.Name)
            .Where(name => name.EndsWith("Synchronizer", StringComparison.Ordinal) && !AiSynchronizers.ContainsKey(name))
            .ToArray();

    /// <summary>Every room type and concrete room class of the game and how the AI seat readiness (AiOwedInput,
    /// AiHumanOwes) reads the input a player owes in it. A room the readiness does not know could wait for input it
    /// cannot see, so a build adding one (a new room type, or a new room class, a subclass of a known one included)
    /// keeps AI teammates off until it is classified here (InstallAiTeammates). The map-vote exit stays as a
    /// second line of defense.</summary>
    internal static readonly IReadOnlyDictionary<string, string> AiRoomTypes = new Dictionary<string, string> {
        ["Unassigned"] = "no room entered yet: votes for the next room",
        ["Monster"] = "combat turns, then reward sets",
        ["Elite"] = "combat turns, then reward sets",
        ["Boss"] = "combat turns, reward sets, then votes for the next act",
        ["Treasure"] = "treasure votes",
        ["Shop"] = "the shop, then votes for the next room",
        ["Event"] = "events and shared-event votes, and an event's own combat",
        ["RestSite"] = "rest sites",
        ["Map"] = "votes for the next room",
    };
    internal static readonly IReadOnlyDictionary<Type, string> AiRoomClasses = new Dictionary<Type, string> {
        [typeof(CombatRoom)] = "combat turns, then reward sets",
        [typeof(EventRoom)] = "events and shared-event votes",
        [typeof(MerchantRoom)] = "the shop, then votes for the next room",
        [typeof(RestSiteRoom)] = "rest sites",
        [typeof(TreasureRoom)] = "treasure votes",
        [typeof(MapRoom)] = "votes for the next room",
    };
    internal static string[] AiUnclassifiedRooms(Type roomTypes, IEnumerable<Type> types) =>
        Enum.GetNames(roomTypes).Where(name => !AiRoomTypes.ContainsKey(name)).Select(name => roomTypes.Name + "." + name)
            .Concat(types.Where(type => type is { IsClass: true, IsAbstract: false } &&
                    typeof(AbstractRoom).IsAssignableFrom(type) && !AiRoomClasses.ContainsKey(type))
                .Select(type => type.FullName!))
            .ToArray();

    /// <summary>Turns AI teammates off (the installer throws, GameFeatures rolls it back) when the loaded game exposes
    /// a synchronizer or a room the AI seat readiness does not classify: the run could then wait on a seat input the
    /// escalation cannot see.</summary>
    internal static void AiReadinessGuard(Type manager, Type roomTypes, IEnumerable<Type> gameTypes)
    {
        if (AiUnclassifiedSynchronizers(manager) is [_, ..] synchronizers) {
            Godot.GD.Print("[HumanPlayRecorder] AI teammates off: the game exposes synchronizers the AI seat " +
                "readiness does not read: " + string.Join(", ", synchronizers));
            throw new InvalidOperationException("AI_READINESS_UNCLASSIFIED");
        }
        if (AiUnclassifiedRooms(roomTypes, gameTypes) is [_, ..] rooms) {
            Godot.GD.Print("[HumanPlayRecorder] AI teammates off: the game defines rooms the AI seat readiness " +
                "does not classify: " + string.Join(", ", rooms));
            throw new InvalidOperationException("AI_ROOM_UNCLASSIFIED");
        }
    }

    internal static int AiOpenHumanChoices => aiHumanChoices.Count;
    /// <summary>A human's reserved choice is open until answered; an AI seat's binds what the innermost staging
    /// command set up for this seat (AiStaging) to this choice id.</summary>
    static void AiChoiceReserved(Player player, uint __result)
    {
        if (!MultiplayerAi.IsAi(player.NetId)) {
            aiHumanChoices[player] = __result;
            return;
        }
        if (AiStaging(player) is not { } staged) return;
        staged.Reserved = true;
        var shown = LiveObservation.CurrentSelection(player);
        staged.Selection = ReferenceEquals(shown, staged.SelectionBefore) ? null : shown;
        aiReserved[(player, __result)] = staged;
    }
    static void AiHumanChoiceAnswered(Player player, uint choiceId)
    {
        if (aiHumanChoices.TryGetValue(player, out uint open) && open == choiceId) aiHumanChoices.Remove(player);
    }
    static async Task<PlayerChoiceResult> AiHumanAwaitChoice(Task<PlayerChoiceResult> task, Player player, uint choiceId)
    {
        try { return await task; }
        finally { AiHumanChoiceAnswered(player, choiceId); }
    }
    static void AiFallbackSeat(Player player, long now)
    {
            var run = RecorderMod.run!;
            object? decision = null;
            Action? execute = null;
            if (AiPendingChoice(player) is { Id: var choice }) {
                var result = AiChoiceDefault(player);
                // Without a result (game code this mod does not know, reading a type only chosen at run time) the
                // seat does nothing here; its wait does not move, so AiFallbackEscalation takes it further.
                if (result is not null) {
                    decision = ("choice", choice);
                    AdvisorTrace($"AI choice fallback pending seat={run.GetPlayerSlotIndex(player)} choice={choice}");
                    execute = () => AiSubmit(player, new PlayerChoiceMessage { choiceId = choice, result = result.ToNetData() });
                }
            }
            else if (AiCurrentRewards(player) is { } set) {
                if (AiRewardSelecting(set) || RunManager.Instance.ActionExecutor.IsRunning) { }
                else if (AiRewardDefault(set, RunManager.Instance.RunLocationTargetedBuffer.CurrentLocation) is { } message) {
                    decision = (set, message.GetType(), message is RewardSelectedMessage select ? select.rewardIndex : -1);
                    execute = () => AiSubmit(player, message);
                }
            }
            else if (RunManager.Instance.ActionExecutor.IsRunning && run.CurrentRoom is not CombatRoom ||
                aiBusy.TryGetValue(player, out var busy) && !busy.IsCompleted) { }
            else if (run.CurrentRoom is CombatRoom { CombatState.CurrentSide: MegaCrit.Sts2.Core.Combat.CombatSide.Player } &&
                player.PlayerCombatState is { } combat && combat.Phase.ToString() == "Play" &&
                !MegaCrit.Sts2.Core.Combat.CombatManager.Instance.IsPlayerReadyToEndTurn(player) &&
                !AiHasRewards(player)) {
                // Every play moves a card or spends energy, so a turn the AI is still
                // playing keeps restarting the clock; a stalled turn does not.
                decision = (run.CurrentRoom, combat.TurnNumber, combat.Energy, combat.Hand.Cards.Count,
                    combat.DrawPile.Cards.Count, combat.DiscardPile.Cards.Count, combat.ExhaustPile.Cards.Count,
                    player.Potions.Count());
                execute = () => AiEnqueue(player, new EndPlayerTurnAction(player, combat.TurnNumber));
            }
            else {
                var options = AiOptions(player);
                var option = AiLeastHarm.Choose(options);
                if (option is not null) {
                    decision = (run.CurrentRoom, string.Join("\n", options.Select(candidate => candidate.Binding)));
                    execute = () => AiExecute(player, option);
                }
                else if (AiRestSiteOpen(player)) {
                    // Only disabled options remain (nothing to upgrade, a relic that keeps
                    // the rest site open): a human leaves, which sends the native skip.
                    decision = (run.CurrentRoom, "rest-skip");
                    execute = () => AiSubmit(player, new RestSiteSkippedMessage {
                        Location = RunManager.Instance.RunLocationTargetedBuffer.CurrentLocation });
                }
            }
            if (!aiFallbackDeadline.Due(player, decision, now, AiFallbackDelay) || execute is null) return;
            execute();
            AiClearPresence(player);
            Godot.GD.Print($"[HumanPlayRecorder] AI fallback seat={run.GetPlayerSlotIndex(player)} reason=policy-unavailable-or-unsupported wait=5s");
            aiFallbackDeadline.Progress(player);
            AiAdvisor.InvalidateDecisions();
            advisorCaptured.Clear();
            MarkAdvisorDirty();
    }
    /// <summary>A card reward's default: skip it when the reward and its set allow that, else take the first card
    /// that is not a curse or status.</summary>
    static PlayerChoiceResult AiCardRewardDefault(Player player, CardReward reward) =>
        reward.CanSkip && AiRewardSetOf(player, reward)?.DisallowSkipping != true
            ? PlayerChoiceResult.FromIndex(null)
            : PlayerChoiceResult.FromIndex(AiLeastHarm.CardIndex(reward.Cards.ToArray()));
    /// <summary>True while the game still waits for this seat's rest site to complete.</summary>
    internal static bool AiRestSiteOpen(Player player)
    {
        var sites = (System.Collections.IList)RestSites.List.GetValue(RunManager.Instance.RestSiteSynchronizer)!;
        int seat = run?.GetPlayerSlotIndex(player) ?? -1;
        if (seat < 0 || seat >= sites.Count) return false;
        var done = (TaskCompletionSource)RestSites.Completion.GetValue(sites[seat])!;
        return !done.Task.IsCompleted;
    }
    internal static bool AiFallbackPending(Player player, uint choice, long now, PlayerChoiceResult result,
        Action<uint, PlayerChoiceResult> submit)
    {
        if (!aiFallbackDeadline.Due(player, ("choice", choice), now, AiFallbackDelay)) return false;
        submit(choice, result);
        aiFallbackDeadline.Progress(player);
        return true;
    }
}
