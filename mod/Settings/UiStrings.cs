using System.Text.Json;

namespace HumanPlayRecorder.Settings;

// Shared embedded table lookup, also usable before the game ABI has been admitted.
internal static class UiStrings
{
    static readonly Dictionary<string, Dictionary<string, string>> tables = Load();

    internal static string Get(string key, string language) => Find(key, language) ?? key;

    internal static string? Find(string key, string language)
    {
        if (tables.TryGetValue(language, out var table) && table.TryGetValue(key, out var text)) return text;
        if (tables.TryGetValue("eng", out table) && table.TryGetValue(key, out text)) return text;
        return null;
    }

    static Dictionary<string, Dictionary<string, string>> Load()
    {
        try
        {
            using var stream = typeof(UiStrings).Assembly.GetManifestResourceStream("HumanPlayRecorder.ui_strings.json")
                ?? throw new FileNotFoundException("ui_strings.json is not embedded in the DLL");
            return JsonSerializer.Deserialize<Dictionary<string, Dictionary<string, string>>>(stream) ?? new();
        }
        catch (Exception e)
        {
            Console.Error.WriteLine("[HumanPlayRecorder] ui strings failed: " + e);
            return new();
        }
    }
}
