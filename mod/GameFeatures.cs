using System.Reflection;
using HarmonyLib;

namespace HumanPlayRecorder;

/// <summary>A part of the mod that the start-up self-check (GameDependencies) can switch off on its own.</summary>
public enum GameFeature
{
    Recording,
    MainMenu,
    ReplayBrowser,
    Settings,
    OriginalRules,
    Recommendations,
    CombatAdvice,
    MapAdvice,
    EventAdvice,
    RestSiteAdvice,
    ShopAdvice,
    TreasureAdvice,
    CardRewardAdvice,
    RewardsAdvice,
    CardSelectionAdvice,
    AiTeammates,
    /// <summary>Recording of multiplayer runs: the treasure vote. Without it only solo runs are recorded.</summary>
    MultiplayerRecording,
}

/// <summary>Which features run on the loaded game. A feature is off when a game member it depends on is missing
/// (GameDependencies), when one of its Harmony patches cannot be applied, or when a feature it needs is off.</summary>
public static class GameFeatures
{
    internal static readonly GameFeature[] Screens = [
        GameFeature.CombatAdvice, GameFeature.MapAdvice, GameFeature.EventAdvice, GameFeature.RestSiteAdvice,
        GameFeature.ShopAdvice, GameFeature.TreasureAdvice, GameFeature.CardRewardAdvice, GameFeature.RewardsAdvice,
        GameFeature.CardSelectionAdvice,
    ];
    // Screen advice runs inside the advisor. An AI teammate is driven by the advisor and, on every screen, acts
    // through that screen's legal options (GameOptionAdapters), which the self-check charges to it directly
    // (GameDependencies.Calls); a screen whose advice is off refuses the AI seat's advice and its timed fallback acts.
    static GameFeature[] Requires(GameFeature feature) => feature switch {
        GameFeature.AiTeammates => [GameFeature.Recommendations],
        GameFeature.MultiplayerRecording => [GameFeature.Recording],
        // The settings installer installs the original rules and holds their only switch.
        GameFeature.OriginalRules => [GameFeature.Settings],
        _ when Screens.Contains(feature) => [GameFeature.Recommendations],
        _ => [],
    };

    static readonly object gate = new();
    static readonly Dictionary<GameFeature, List<string>> failures = new();
    static readonly Dictionary<GameFeature, List<(MethodBase Original, MethodInfo Patch)>> applied = new();
    // The undo of each activation (event handler, frame hook, background start) a feature ran, in order.
    static readonly Dictionary<GameFeature, List<Action>> active = new();
    static readonly Dictionary<GameFeature, Harmony> owners = new();
    static GameDependencies.Report? appliedReport;
    internal static Action<string> Log = line => Godot.GD.Print(line);

    public static bool Enabled(GameFeature feature)
    {
        lock (gate) if (failures.ContainsKey(feature)) return false;
        return Requires(feature).All(Enabled);
    }

    /// <summary>Why the feature is off: its own failed members/patches, or the features it needs.</summary>
    public static IReadOnlyList<string> Reasons(GameFeature feature)
    {
        lock (gate) {
            var own = failures.GetValueOrDefault(feature)?.ToList() ?? [];
            own.AddRange(Requires(feature).Where(required => !Enabled(required)).Select(required => "requires " + required));
            return own;
        }
    }

    /// <summary>Applies the self-check of the loaded game to every feature and logs the result.</summary>
    internal static void Apply(GameDependencies.Report report)
    {
        lock (gate) {
            if (ReferenceEquals(appliedReport, report)) return;
            appliedReport = report;
        }
        Log($"[HumanPlayRecorder] self-check: {report.Checked} references ({report.GameMembers} game members) " +
            $"resolved in {report.Elapsed.TotalMilliseconds:F0} ms, {report.Failures.Count} failed");
        foreach (var failure in report.Failures)
            Log($"[HumanPlayRecorder] self-check: missing {failure.Member}: {failure.Error}");
        foreach (var entry in report.UnknownEntries)
            Log("[HumanPlayRecorder] self-check: unknown feature entry " + entry);
        foreach (var feature in Enum.GetValues<GameFeature>())
            foreach (string failure in report.FailuresOf(feature)) Disable(feature, failure);
        foreach (var feature in Enum.GetValues<GameFeature>())
            Log($"[HumanPlayRecorder] self-check: {feature} " + (Enabled(feature) ? "on" : "off: " + string.Join("; ", Reasons(feature))));
    }

    /// <summary>Runs a feature's installer, unless the feature is off. The installer applies its patches and queues
    /// what it registers (<see cref="GamePatcher.Activate"/>); the registrations run only once every patch applied.
    /// A patch the installer cannot apply, an exception it throws or a registration that throws turns the feature off
    /// and undoes all of it: its patches, its registrations, and those of the features that need it.</summary>
    internal static void Install(GameFeature feature, Harmony harmony, Action<GamePatcher> install)
    {
        if (!Enabled(feature)) { Log($"[HumanPlayRecorder] {feature} not installed: " + string.Join("; ", Reasons(feature))); return; }
        lock (gate) owners[feature] = harmony;
        var patcher = new GamePatcher(harmony, feature);
        var watch = System.Diagnostics.Stopwatch.StartNew();
        try { install(patcher); }
        catch (Exception error) { Disable(feature, "installer failed: " + RunStartDiagnostics.Describe(error)); return; }
        Log($"[HumanPlayRecorder] {feature} installed in {watch.ElapsedMilliseconds} ms");
        void Undo(Action off)
        {
            lock (gate) {
                if (!active.TryGetValue(feature, out var undo)) active[feature] = undo = new();
                undo.Add(off);
            }
        }
        foreach (var activation in patcher.Activations) {
            if (!Enabled(feature)) return;
            try { activation(Undo); }
            catch (Exception error) { Disable(feature, "activation failed: " + RunStartDiagnostics.Describe(error)); return; }
        }
    }

    internal static void Disable(GameFeature feature, string reason)
    {
        lock (gate) {
            if (!failures.TryGetValue(feature, out var reasons)) failures[feature] = reasons = new();
            if (reasons.Contains(reason)) return;
            reasons.Add(reason);
        }
        Log($"[HumanPlayRecorder] {feature} off: {reason}");
        RollBack(feature);
    }

    // Undoes what an installed feature did, and what the features that need it did.
    static void RollBack(GameFeature feature)
    {
        List<(MethodBase Original, MethodInfo Patch)> patches;
        List<Action> registrations;
        Harmony? owner;
        lock (gate) {
            patches = applied.Remove(feature, out var p) ? p : [];
            registrations = active.Remove(feature, out var r) ? r : [];
            owner = owners.GetValueOrDefault(feature);
        }
        for (int at = registrations.Count - 1; at >= 0; at--)
            try { registrations[at](); }
            catch (Exception error) { Log($"[HumanPlayRecorder] {feature}: could not undo a registration: {error.GetType().Name}"); }
        foreach (var (original, patch) in patches)
            try { owner!.Unpatch(original, patch); }
            catch (Exception error) { Log($"[HumanPlayRecorder] {feature}: could not remove patch {patch.Name}: {error.GetType().Name}"); }
        foreach (var dependent in Enum.GetValues<GameFeature>().Where(other => Requires(other).Contains(feature)))
            RollBack(dependent);
    }

    internal static void Applied(GameFeature feature, MethodBase original, IEnumerable<MethodInfo> patches)
    {
        lock (gate) {
            if (!applied.TryGetValue(feature, out var list)) applied[feature] = list = new();
            list.AddRange(patches.Select(patch => (original, patch)));
        }
    }

    internal static void Unapplied(GameFeature feature, MethodBase original, MethodInfo patch)
    {
        lock (gate) applied.GetValueOrDefault(feature)?.RemoveAll(entry => entry.Original == original && entry.Patch == patch);
    }

    /// <summary>The patches and the registrations (<see cref="GamePatcher.Activate"/>) a feature holds now.</summary>
    internal static (IReadOnlyList<(MethodBase Original, MethodInfo Patch)> Patches, int Registrations) Held(GameFeature feature)
    {
        lock (gate) return (applied.GetValueOrDefault(feature)?.ToArray() ?? [], active.GetValueOrDefault(feature)?.Count ?? 0);
    }

    /// <summary>Test isolation only: forgets every failure and applied patch.</summary>
    internal static void Reset() { lock (gate) { failures.Clear(); applied.Clear(); active.Clear(); owners.Clear(); appliedReport = null; } }
}

/// <summary>The Harmony of one feature's installer. A missing target, a patch method that uses a missing game member
/// or a patch Harmony rejects turns the feature off instead of throwing into the game; a target is never guessed.
/// Converted from a plain Harmony (tests), it patches as Harmony does.</summary>
public sealed class GamePatcher
{
    readonly Harmony harmony;
    readonly GameFeature? feature;
    internal GamePatcher(Harmony harmony, GameFeature? feature) { this.harmony = harmony; this.feature = feature; }
    public static implicit operator GamePatcher(Harmony harmony) => new(harmony, null);
    public Harmony Harmony => harmony;
    public string Id => harmony.Id;

    public MethodInfo? Patch(MethodBase? original, HarmonyMethod? prefix = null, HarmonyMethod? postfix = null,
        HarmonyMethod? transpiler = null, HarmonyMethod? finalizer = null)
    {
        if (feature is not { } owner) return harmony.Patch(original, prefix, postfix, transpiler, finalizer);
        if (!GameFeatures.Enabled(owner)) return null;
        var methods = new[] { prefix, postfix, transpiler, finalizer }.Where(m => m?.method is not null).Select(m => m!.method).ToArray();
        string patchNames = string.Join(",", methods.Select(m => m.DeclaringType?.Name + "." + m.Name));
        if (original is null) { GameFeatures.Disable(owner, "patch target not found for " + patchNames); return null; }
        string target = original.DeclaringType?.FullName + "::" + original.Name;
        foreach (var method in methods)
            if (GameDependencies.Current.FailuresOf(method) is { Count: > 0 } missing) {
                GameFeatures.Disable(owner, $"patch {target} <- {patchNames}: " + missing[0]);
                return null;
            }
        try {
            var replacement = harmony.Patch(original, prefix, postfix, transpiler, finalizer);
            GameFeatures.Applied(owner, original, methods);
            return replacement;
        } catch (Exception error) {
            GameFeatures.Disable(owner, $"patch {target} <- {patchNames} rejected: " + (error.InnerException ?? error).Message);
            return null;
        }
    }

    public void Unpatch(MethodBase original, MethodInfo patch)
    {
        harmony.Unpatch(original, patch);
        if (feature is { } owner) GameFeatures.Unapplied(owner, original, patch);
    }

    internal readonly List<Action<Action<Action>>> Activations = new();
    /// <summary>Queues what the installer registers outside Harmony (event handlers, frame hooks, a native
    /// resolver, background starts). It runs only after the whole installer applied its patches, and is undone when
    /// the feature turns off. A plain Harmony (tests) runs it at once. Its undo is registered before it runs, so
    /// <c>off</c> must also undo whatever part of <c>on</c> ran before a throw (an unsubscribe, a flag reset).</summary>
    public void Activate(Action on, Action off) => Activate(undo => { undo(off); on(); });
    /// <summary>An activation of several steps: it hands each step's undo to <c>undo</c> as soon as that step took
    /// effect, so a step that throws leaves only undone steps behind.</summary>
    public void Activate(Action<Action<Action>> steps)
    {
        if (feature is null) steps(_ => { });
        else Activations.Add(steps);
    }
}
