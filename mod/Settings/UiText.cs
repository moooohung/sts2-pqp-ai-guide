using System.Globalization;
using Godot;
using MegaCrit.Sts2.Core.Localization;

namespace HumanPlayRecorder.Settings;

/// <summary>
/// The mod's own UI strings (Localization/ui_strings.json, embedded in the DLL as
/// language code → key → text) in the game's current language, falling back to eng.
/// </summary>
public static class UiText
{
    const string Fallback = "eng";
    static bool subscribed;

    /// <summary>Raised on the main thread after the player changed the game's language.</summary>
    public static event Action? LanguageChanged;

    public static string Language => LocManager.Instance?.Language ?? Fallback;
    public static CultureInfo Culture => LocManager.Instance?.CultureInfo ?? CultureInfo.InvariantCulture;

    public static string Get(string key)
    {
        Subscribe();
        // An edition's own wording ("offline_<key>") replaces the shared text where it exists.
        if (Edition.TextVariant is { } variant && UiStrings.Find(variant + key, Language) is { } edition) return edition;
        return UiStrings.Get(key, Language);
    }

    public static string Format(string key, string value) => Get(key).Replace("{0}", value);

    internal static void Subscribe()
    {
        // Original-DLL verification has localization but no Godot native host.
        if (MegaCrit.Sts2.Core.TestSupport.TestMode.IsOn) return;
        if (subscribed || LocManager.Instance is null) return;
        subscribed = true;
        // Deferred: LocManager iterates its callback list while it notifies, and the
        // first lookup can happen inside that notification (the main menu reloads then).
        Callable.From(() => UiGuard.Run("language subscription", () =>
            LocManager.Instance.SubscribeToLocaleChange(() => UiGuard.Run("language change", () => LanguageChanged?.Invoke()))))
            .CallDeferred();
    }

}
