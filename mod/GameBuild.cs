using System.Reflection;
using System.Security.Cryptography;
using System.Text.Json;

namespace HumanPlayRecorder;

/// <summary>The game build the mod, its policy and its simulator were verified against (game-build.json). The mod
/// runs on any build; on another one the start-up self-check (GameDependencies) decides which features run.</summary>
public static class GameBuild
{
    static readonly JsonDocument Build = JsonDocument.Parse(
        typeof(GameBuild).Assembly.GetManifestResourceStream("HumanPlayRecorder.game-build.json")
        ?? throw new InvalidOperationException("game build pin missing"));
    public static string Version => Build.RootElement.GetProperty("version").GetString()!;
    public static string Sha256 => Build.RootElement.GetProperty("sha256").GetString()!;
    static Lazy<(string Location, string Sha256)?> running = new(HashLoadedGame);
    /// <summary>SHA-256 of the loaded game assembly, or null when it cannot be read. The game DLL is hashed once per
    /// session, off the main thread at start-up (ReleaseBootstrap).</summary>
    public static string? RunningSha256 => running.Value?.Sha256;
    /// <summary>The loaded game is the verified build.</summary>
    public static bool Verified => RunningSha256 == Sha256;
    static (string, string)? HashLoadedGame()
    {
        try {
            string location = Assembly.Load("sts2").Location;
            return (location, HashFile(location));
        }
        catch (Exception) { return null; }
    }
    /// <summary>SHA-256 of a file; the loaded game DLL's is <see cref="RunningSha256"/>, not hashed again.</summary>
    internal static string FileSha256(string path) =>
        running.Value is { } game && string.Equals(Path.GetFullPath(path), Path.GetFullPath(game.Location), StringComparison.OrdinalIgnoreCase)
            ? game.Sha256 : HashFile(path);
    static string HashFile(string path)
    {
        using var file = File.OpenRead(path);
        return Convert.ToHexStringLower(SHA256.HashData(file));
    }
    /// <summary>Test isolation only: the next use hashes the game DLL again.</summary>
    internal static void ForgetRunningHash() => running = new(HashLoadedGame);
    // The authenticated publisher labels a policy with the game version (`game_version`) and binds it to the full
    // game DLL hash (`game_dll_sha256` in the weights metadata, checked by PolicyCache), so the label alone is the
    // version of this pin.
    public static string PolicyTag => Version;
    // Policy and simulator compatibility are separate from recorder compatibility: this switch turns the guide and
    // AI teammates on or off for this pin; tests/PackagingCheck reads the same flag from the DLL.
    public static bool PolicyEnabled => Build.RootElement.GetProperty("policy_enabled").GetBoolean();
    public static string VanillaFingerprint
    {
        get
        {
            using var stream = typeof(GameBuild).Assembly.GetManifestResourceStream("HumanPlayRecorder.vanilla-content.json")
                ?? throw new InvalidOperationException("vanilla catalog missing");
            using var catalog = JsonDocument.Parse(stream);
            return catalog.RootElement.GetProperty("fingerprint").GetString()!;
        }
    }
}
