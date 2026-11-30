using Godot;
using HarmonyLib;
using HumanPlayRecorder.Settings;

namespace HumanPlayRecorder.Recommend;

/// <summary>In-game AI recommendation badges. Their settings rows belong to ModSettingsUi, which RecorderMod.Init
/// installs whether or not the guide is on.</summary>
public static class Recommendations
{
    /// <summary>Call once on the game's main thread from RecorderMod.Init, with the recorder's Harmony.</summary>
    public static void Install(GamePatcher harmony)
    {
        // The recorder keeps working when the advice UI cannot be installed.
        UiGuard.Run("badge install", () =>
        {
            BadgeHooks.Install(harmony);
            harmony.Activate(Badges.Subscribe, Badges.Unsubscribe);
        });
#if DEBUG
        if (Advice.Preview)
            GD.Print("[HumanPlayRecorder] recommendation badges: preview probabilities (HPR_AI_BADGE_PREVIEW=1, Debug build)");
#endif
    }
}
