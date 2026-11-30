using System.Text.Json;

namespace HumanPlayRecorder.Settings;

public static class OriginalRulesSettings
{
    sealed record Saved(bool enabled);
    static readonly string PathName = Path.Combine(Edition.DataDirectory, "original-rules.json");
    static bool? enabled;
    public static event Action? Changed;
    /// <summary>On only while the original rules run on this game build (GameFeature.OriginalRules, which needs
    /// Settings): where they are off, the saved choice is kept but never reported or changed.</summary>
    public static bool Enabled
    {
        get => GameFeatures.Enabled(GameFeature.OriginalRules) && (enabled ??= Load());
        set
        {
            if (!GameFeatures.Enabled(GameFeature.OriginalRules) || Enabled == value) return;
            try
            {
                Directory.CreateDirectory(Path.GetDirectoryName(PathName)!);
                File.WriteAllBytes(PathName + ".tmp", JsonSerializer.SerializeToUtf8Bytes(new Saved(value)));
                File.Move(PathName + ".tmp", PathName, true);
                enabled = value;
                Changed?.Invoke();
            }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException)
            { UiGuard.Report("original rules setting", e); }
        }
    }
    static bool Load()
    {
        try { return File.Exists(PathName) && JsonSerializer.Deserialize<Saved>(File.ReadAllBytes(PathName))?.enabled == true; }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or JsonException)
        { UiGuard.Report("original rules setting", e); return false; }
    }
    internal static string NoticeText(string key)
    {
        string value = UiText.Get(key);
        return value != key ? value : UiText.Get("original_rules_standard_only");
    }
}
