using System.Runtime.CompilerServices;
using MegaCrit.Sts2.Core.Modding;

namespace HumanPlayRecorder;

// Keep the loader boundary free of game-state types: the notice and the self-check run whatever the game build,
// and a failure inside RecorderMod.Init (which runs the self-check and installs each feature on its own) never
// escapes into the game's mod loader.
[ModInitializer(nameof(Init))]
public static class ReleaseBootstrap
{
    public static void Init()
    {
        if (Edition.StandDownReason() is { } standDown)
        {
            Console.WriteLine($"[{Edition.ModId}] disabled: {standDown}.");
            return;
        }
        // The one hash of the game DLL (GameBuild.RunningSha256) and the start-up self-check run side by side off the
        // main thread; RecorderMod.Init waits only for the self-check, the notice below for the hash.
        var identify = Task.Run(() => GameBuild.RunningSha256);
        try { StartSelfCheck(); InstallMod(); }
        catch (Exception error) { Console.WriteLine("[HumanPlayRecorder] start-up failed: " + error); }
        string? hash = identify.GetAwaiter().GetResult();
        if (hash != GameBuild.Sha256)
        {
            Console.WriteLine(hash is null
                ? "[HumanPlayRecorder] game build could not be identified; running unverified."
                : $"[HumanPlayRecorder] game build {hash} is not the verified {GameBuild.Version} build {GameBuild.Sha256}; running unverified.");
            UnverifiedBuildNotice.Schedule(hash);
        }
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    static void StartSelfCheck() => _ = Task.Run(() => GameDependencies.Current);

    [MethodImpl(MethodImplOptions.NoInlining)]
    static void InstallMod() => RecorderMod.Init();
}
