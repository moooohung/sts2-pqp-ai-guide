using System.Text.Json;

namespace HumanPlayRecorder.Settings;

// What this PC may send: training consent (asked once; until answered it is "no") and replay
// saving (default on). A run's recording leaves the PC only when at least one is on
// (UploadPolicy); training consent alone decides whether the server may train on it.
public static class SharingSettings
{
    sealed record Saved(bool asked = false, bool training = false, bool replay_saving = true);
    // Not readonly: the tests point it at a scratch file (ModRecheckRegressionTests, built DLL).
    static string PathName = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
        "HumanPlayRecorder", "training-consent.json");
    // Only a successful read is kept. An absent file gives the defaults, as published. An existing file that
    // cannot be read or parsed (locked, I/O error, malformed, null) gives the defaults for display only:
    // Readable stays false, which holds every upload (ReplayLinks.Stamp), shows no consent prompt and writes
    // nothing over the file, until a later read succeeds. Holding uploads removes nothing by itself; the published
    // 72-hour expiry of ordinary multiplayer files and the Delete All cutoff still apply.
    static Saved? saved;
    // Reads and writes of `saved` and the file are serialized, so a worker's stale read never replaces a value
    // saved after it began.
    static readonly object sync = new();
    // Tests only: runs between reading the file and keeping what was read.
    internal static Action? ReadForTest;
    static Saved State => Current() ?? new();
    internal static bool Readable => Current() is not null;
    public static event Action? Changed;

    public static bool TrainingAsked => State.asked;
    public static bool TrainingConsent
    {
        get => State.asked && State.training;
        set => Save(s => s with { asked = true, training = value });
    }
    public static bool ReplaySaving
    {
        get => State.replay_saving;
        set => Save(s => s with { replay_saving = value });
    }

    static void Save(Func<Saved, Saved> change)
    {
        try
        {
            lock (sync)
            {
                // A file that exists but cannot be read is never overwritten by a document built from the defaults.
                if (Current() is not { } current) return;
                var next = change(current);
                if (next == current) return;
                // Uploads in flight are cancelled before the new choice can be seen, and before Changed runs.
                using (UploadQueue.BeginChoicesChange())
                {
                    Directory.CreateDirectory(Path.GetDirectoryName(PathName)!);
                    File.WriteAllBytes(PathName + ".tmp", JsonSerializer.SerializeToUtf8Bytes(next));
                    File.Move(PathName + ".tmp", PathName, true);
                    saved = next;
                }
            }
            Changed?.Invoke();
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        { UiGuard.Report("sharing settings", e); }
    }

    static Saved? Current()
    {
        if (Volatile.Read(ref saved) is { } known) return known;
        lock (sync)
        {
            if (saved is { } read) return read;
            try
            {
                if (!File.Exists(PathName)) return saved = new();
                byte[] bytes = File.ReadAllBytes(PathName);
                ReadForTest?.Invoke();
                return saved = JsonSerializer.Deserialize<Saved>(bytes) ??
                    throw new JsonException("sharing settings file holds null");
            }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException or JsonException)
            { UiGuard.Report("sharing settings", e); return null; }
        }
    }

    // Only when the choices are known: an unreadable file never brings the first-launch prompt back.
    internal static bool ShouldOfferTrainingConsent => Readable && (!TrainingAsked || DebugUiCapture.Active);

    // Main thread, first main menu: every player answers once, new or existing.
    internal static void OfferTrainingConsent()
    {
        if (!ShouldOfferTrainingConsent) return;
        var text = ConsentPopup.Text(UiText.Get);
        GamePopup.EnqueueContent(text.Title, 900, area => ConsentPopup.Fill(area, text.Body),
            new(text.Agree, () => UiGuard.Run("training consent", () => TrainingConsent = true)),
            new(text.Decline, () => UiGuard.Run("training consent", () => TrainingConsent = false)),
            debugName: "training-consent");
    }
}
