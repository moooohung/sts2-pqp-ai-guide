using System.Text.Json;
using HarmonyLib;
using HumanPlayRecorder.Ai;
using HumanPlayRecorder.Settings;
using MegaCrit.Sts2.Core.Runs;
using MegaCrit.Sts2.Core.TestSupport;
using MegaCrit.Sts2.Core.Unlocks;

namespace HumanPlayRecorder;

public static partial class RecorderMod
{
    static SynchronizationContext? advisorMain;
    static long advisorEpoch;
    static bool advisorActive, advisorLoaded;
    static bool advisorReplayable;
    static int advisorSequence;
    static RunHeader? advisorRecordingHeader;
    static Task? terminalAdvisorDrain;
    static long terminalAdvisorEpoch;
    static readonly TimeSpan TerminalAdvisorDrainTimeout = TimeSpan.FromSeconds(2);
    static readonly SortedDictionary<int, string> advisorInputs = new();
    static bool AdvisorRequiresLiveContent =>
        !VanillaGuard.ContentPools.IsNeutralized && VanillaGuard.ContentPools.NonNeutralizationReason is not null;

    // Training consent, replay saving, data deletion, local storage, original rules and the mod list name live in
    // the settings UI, so it never depends on the guide switch below.
    static void InstallSettingsUi(GamePatcher harmony) => ModSettingsUi.Install(harmony);

    static void InstallAdvisorIntegration(GamePatcher harmony)
    {
        if (!GameBuild.PolicyEnabled) return;
        Recommend.Recommendations.Install(harmony);
        InstallAdvisorDecisions(harmony);
        harmony.Patch(AccessTools.Method(typeof(RunManager), nameof(RunManager.CleanUp)),
            prefix: new HarmonyMethod(typeof(RecorderMod), nameof(StopAdvisor)));
        harmony.Patch(AccessTools.Method(typeof(LocalJournal), nameof(LocalJournal.Invalidate)),
            postfix: new HarmonyMethod(typeof(RecorderMod), nameof(AdvisorCaptureFailed)));
        harmony.Activate(() => { InstallBridgeResolver(); bridgeResolver = true; }, () => bridgeResolver = false);
        harmony.Activate(undo => {
            AiAdvisor.Install(harmony);
            var (searches, deadline, log) = (AiAdvisor.SearchesSeat, AiAdvisor.SeatDeadline, AiAdvisor.Log);
            undo(() => (AiAdvisor.SearchesSeat, AiAdvisor.SeatDeadline, AiAdvisor.Log) = (searches, deadline, log));
            // Decision-time search plays the host's AI teammates; the human's badges stay the policy's.
            AiAdvisor.SearchesSeat = seat => run is { } state && seat < state.Players.Count && AiOwned(state.Players[seat]);
            AiAdvisor.SeatDeadline = seat => run is { } state && seat < state.Players.Count
                ? aiFallbackDeadline.ActBy(state.Players[seat], System.Diagnostics.Stopwatch.GetTimestamp(), AiFallbackDelay,
                    (long)(System.Diagnostics.Stopwatch.Frequency * AiActMarginSeconds))
                : long.MaxValue;
            AiAdvisor.Log = line => AdvisorLog(line);
            advisorMain = SynchronizationContext.Current;
            undo(EndAdvisor);
        });
        harmony.Activate(() => AiAdvisor.Changed += AdvisorChanged, () => AiAdvisor.Changed -= AdvisorChanged);
        harmony.Activate(() => RecommendationSettings.ShowRecommendationsChanged += RecommendationsToggled,
            () => RecommendationSettings.ShowRecommendationsChanged -= RecommendationsToggled);
    }
    static void AdvisorChanged()
    {
        AdvisorLog($"status={AiAdvisor.Status} failure={AiAdvisor.LastFailureKind} " +
            $"refused={AiAdvisor.LastRefusal is not null} unavailable={AiAdvisor.UnavailableReason is not null} " +
            $"advice={AiAdvisor.AdviceForSeat(runLocalSeat)?.Count ?? -1} path={AiAdvisor.LastAdvicePath ?? "-"} " +
            $"active={advisorActive} loaded={advisorLoaded}");
        // Several refusal paths (budget overruns, native legal-set or bridge errors) leave no
        // other trace; log each new reason once so a silent teammate fallback is diagnosable.
        if (AiAdvisor.LastRefusal is { } refusal && refusal != loggedRefusal)
            AdvisorTrace("refusal " + (refusal.Length > 300 ? refusal[..300] : refusal));
        loggedRefusal = AiAdvisor.LastRefusal;
    }
    static void RecommendationsToggled() => AdvisorBoundary(() => {
        if (!RecommendationSettings.ShowRecommendations && !MultiplayerAi.HostsAi) StopAdvisor();
        else EnsureLiveAdvisor();
    });

    static readonly Dictionary<string, long> advisorLogged = new(StringComparer.Ordinal);
    // Per-frame paths alternate between states (idle/capturing, refused/ready), so each
    // distinct line prints at most once per interval rather than on every transition.
    static void AdvisorLog(string line)
    {
        long now = Environment.TickCount64;
        lock (advisorLogged) {
            if (advisorLogged.TryGetValue(line, out long last) && now - last < 30_000) return;
            if (advisorLogged.Count >= 256) advisorLogged.Clear();
            advisorLogged[line] = now;
        }
        Godot.GD.Print("[HumanPlayRecorder] advisor " + line);
    }
    static void AdvisorTrace(string message) => AdvisorLog("trace: " + message);
    static string? loggedRefusal;

    static void AdvisorBoundary(Action action)
    {
        try { action(); }
        catch (Exception error) {
            AdvisorTrace("boundary " + RunStartDiagnostics.Describe(error));
            advisorActive = advisorLoaded = false;
            try { AiAdvisor.EndRun(); } catch (Exception) { }
        }
    }

    static void AdvisorMain(Action action)
    {
        if (advisorMain is null) return;
        AdvisorBoundary(() => {
            if (SynchronizationContext.Current == advisorMain) AdvisorBoundary(action);
            else advisorMain.Post(_ => AdvisorBoundary(action), null);
        });
    }

    static void StopAdvisor() => AdvisorMain(() => {
        if (terminalSummary is not null || terminalAdvisorEpoch == advisorEpoch && terminalAdvisorDrain is not null) return;
        ResetAdvisor();
    });
    static void ResetAdvisor()
    {
        advisorEpoch++;
        advisorActive = advisorLoaded = false;
        advisorReplayable = false;
        advisorInputs.Clear();
        ClearAdvisorDecisions();
        advisorSequence = 0;
        AiAdvisor.EndRun();
    }
    // The advisor's undo when Recommendations turns off: the running advisor ends at once (EndRun cancels its
    // queued work and discards a native call's result), a pending hash continuation finds its epoch gone, and
    // AdvisorMain refuses everything later.
    static void EndAdvisor()
    {
        ResetAdvisor();
        advisorMain = null;
    }

    // The game loads mods into its own load context, whose native probing does not reach the mod folder; the bridge
    // binds to the copy shipped beside this assembly. A resolver cannot be removed again, so it is set once and
    // answers only while Recommendations is on.
    static bool bridgeResolver;
    static bool bridgeResolverSet;
    static void InstallBridgeResolver()
    {
        if (bridgeResolverSet) return;
        System.Runtime.InteropServices.NativeLibrary.SetDllImportResolver(typeof(AiAdvisor).Assembly, ResolveBridge);
        bridgeResolverSet = true;
    }
    internal static IntPtr ResolveBridge(string name, System.Reflection.Assembly assembly,
        System.Runtime.InteropServices.DllImportSearchPath? path) =>
        bridgeResolver && name == "sts2_advisor_bridge"
            ? System.Runtime.InteropServices.NativeLibrary.Load(
                Path.Combine(Path.GetDirectoryName(typeof(AiAdvisor).Assembly.Location)!, "sts2_advisor_bridge.dll"))
            : IntPtr.Zero;

    static void RefuseAdvisor(string reason) => AdvisorMain(() => {
        StopAdvisor();
        AiAdvisor.RefuseDecision(0, reason);
    });

    static void AdvisorCaptureFailed(LocalJournal __instance) => AdvisorMain(() => {
        if (ReferenceEquals(__instance, journal)) SwitchAdvisorToLive();
    });

    static void SwitchAdvisorToLive() => AdvisorMain(() => {
        advisorReplayable = false;
        advisorInputs.Clear();
        advisorCaptured.Clear();
        MarkAdvisorDirty();
        AiAdvisor.UseLiveState();
    });

    static void EnsureLiveAdvisor()
    {
        if (!GameBuild.PolicyEnabled || advisorActive || advisorMain is null ||
            !RecommendationSettings.ShowRecommendations && !MultiplayerAi.HostsAi) return;
        var state = RunManager.Instance.DebugOnlyGetState();
        // SetUpSavedMultiplayer sets State, then awaits before InitializeShared sets NetService.
        if (state is null || RunManager.Instance.NetService is not { } net ||
            state.Players.Count is < 1 or > 4) return;
        int seat = ResolveLocalSeat(state, net.NetId);
        if (seat < 0) { AdvisorTrace("local seat unresolved"); return; }
        AdvisorTrace("starting live advisor seat=" + seat);
        if (!ReferenceEquals(run, state)) {
            if (journal is { } previous) { previous.Invalidate(); _ = previous.DisposeAsync(); }
            journal = null; DropLiveSession();
            terminalSummary = null; terminalResult = null; terminalAt = null;
            sequence = 0;
            pendingInputs.Clear(); executingInputs.Clear(); cancelledInputs.Clear();
            ResetInventoryAdapterState();
            PerRunContentGate.Active = null;
        }
        run = state;
        runLocalSeat = seat;
        journal ??= NewJournal(Guid.NewGuid().ToString(), persist: false);
        StartAdvisor(null, state.AscensionLevel, typeof(RunState).Assembly.Location, state, seat);
    }

    static void StartAdvisor(RunHeader? header, int ascension, string gameDll,
        RunState? liveState = null, int liveSeat = 0)
    {
        if (!GameBuild.PolicyEnabled || advisorMain is null) return;
        AdvisorMain(() => {
            if (!RecommendationSettings.ShowRecommendations && !MultiplayerAi.HostsAi) return;
            if (header is not null) advisorRecordingHeader = header;
            var protectedHeader = advisorRecordingHeader;
            var protectedJournal = journal;
            advisorActive = true;
            // The native replay starts only from the game's UnlockState.all profile (sts2_human_replay
            // certification::initialization). A run on any other profile is advised from the live state and
            // keeps its recording, as without the guide, instead of losing it to a replay that cannot start.
            bool replayProfile = header is null || NativeReplayProfile(header.setup);
            // The simulator replays only the verified build; another build is advised from the live state alone.
            advisorReplayable = header is not null && replayProfile && !AdvisorRequiresLiveContent && GameBuild.Verified;
            int seat = header?.local_seat ?? liveSeat;
            var seed = header?.seed ?? liveState!.Rng.Seed.ToString(System.Globalization.CultureInfo.InvariantCulture);
            var party = header?.party ?? liveState!.Players.Select((p, index) =>
                new PartySeat(index, p.Character.Id.Entry)).ToArray();
            var initial = header?.initial_state;
            var setup = header?.setup;
            // A party the original game runs as RunManager.IsSingleplayerOrFakeMultiplayer (one process, no real
            // transport) draws every non-local seat's treasure vote from TreasureRoomRelics in
            // TreasureRoomRelicSynchronizer.VoteForDummyPlayers; the bridge mirrors that only when told. AI-teammate
            // parties run as a network host, so this stays false for them.
            bool fakeMultiplayer = party.Length > 1 && RunManager.Instance.IsSingleplayerOrFakeMultiplayer;
            long epoch = ++advisorEpoch;
            // The actual installed assembly's hash, off-thread (the session's one hash of the game DLL), never
            // assuming that the currently running game matches the bridge's external ABI pin.
            _ = Task.Run(() => GameBuild.FileSha256(gameDll)).ContinueWith(hash => AdvisorMain(() => {
                if (epoch != advisorEpoch || !advisorActive) return;
                if (!hash.IsCompletedSuccessfully) {
                    StopAdvisor();
                    AiAdvisor.RefuseDecision(seat, "GAME_HASH_UNAVAILABLE");
                    return;
                }
                // The bridge and the newest policy the mod has are bound to the verified build. On another build
                // the run start names that build and the advisor reads only the live state (advisorReplayable is
                // off), so no input of the unverified game is ever replayed; ids the policy does not know are
                // blank (ABSENT) as for any unknown content.
                if (hash.Result != GameBuild.Sha256) AdvisorTrace($"unverified game build {hash.Result}: live advice only");
                string start = JsonSerializer.Serialize(new {
                    schema = "sts2-human-run-v2", action_schema = RecordingFormat.ActionSchema,
                    game_dll_sha256 = GameBuild.Sha256, ascension, seed, input_seed = seed,
                    party_size = party.Length, party, local_seat = seat, initial_state = initial, setup,
                    live_advice = true, harness_transport = fakeMultiplayer ? "fake_multiplayer" : null
                }, RecordingFormat.Json);
                AiAdvisor.BindRecordingIntegrity(!replayProfile ? null : () => {
                    bool first = protectedHeader?.Admission.Reject() ?? protectedJournal?.Complete == true;
                    if (first && protectedJournal is { Complete: true }) protectedJournal.Invalidate();
                });
                AiAdvisor.BeginRun(start, GameBuild.PolicyTag,
                    seat, PolicyDirectory);
                if (!advisorReplayable) AiAdvisor.UseLiveState();
                advisorLoaded = true;
                MarkAdvisorDirty();
                FlushAdvisorInputs();
            }), TaskScheduler.Default);
        });
    }

    static bool NativeReplayProfile(ReplaySetup? setup)
    {
        if (setup is null) return false;
        var all = UnlockState.all.ToSerializable();
        var epochs = all.UnlockedEpochs.Order(StringComparer.Ordinal).ToArray();
        var encounters = all.EncountersSeen.Select(e => e.ToString()).Order(StringComparer.Ordinal).ToArray();
        return setup.unlocks.All(u => u.number_of_runs == all.NumberOfRuns &&
            u.epochs.SequenceEqual(epochs) && u.encounters.SequenceEqual(encounters));
    }

    static void FlushAdvisorInputs()
    {
        if (!advisorLoaded) return;
        while (advisorInputs.Remove(advisorSequence, out var json)) {
            AiAdvisor.ConsumeOriginalInput(json);
            advisorSequence++;
        }
    }

    static void AdvisorStamped(RecordedAction action)
    {
        if (advisorMain is null) return;
        AdvisorMain(() => {
            if (!advisorActive) return;
            LiveObservation.InvalidatePreviews();
            AiAdvisor.InvalidateDecisions();
            advisorCaptured.Clear();
            MarkAdvisorDirty();
            if (!advisorReplayable) return;
            string json = JsonSerializer.Serialize(new {
                seq = action.InputSequence, parent_seq = action.ParentSequence,
                before = action.ReplayBefore, action
            }, RecordingFormat.Json);
            // Selectors reserve their sequence before the player chooses.
            // Their complete original input arrives through Observe instead.
            if (action.kind is "Choose" or "PickCardBundle") return;
            advisorInputs[action.InputSequence!.Value] = json;
            FlushAdvisorInputs();
        });
    }

    static void AdvisorCompleted(ActionRow row)
    {
        if (advisorMain is null) return;
        AdvisorMain(() => {
            if (!advisorActive) return;
            MarkAdvisorDirty();
            if (!advisorReplayable) {
                AiAdvisor.InvalidateDecisions();
                advisorCaptured.Clear();
                return;
            }
            if (row.seq < advisorSequence) return;
            string json = JsonSerializer.Serialize(row, RecordingFormat.Json);
            advisorInputs[row.seq] = json;
            FlushAdvisorInputs();
        });
    }
}
