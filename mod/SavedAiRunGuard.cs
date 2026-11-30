using HarmonyLib;
using MegaCrit.Sts2.Core.Nodes.Screens.MainMenu;
using MegaCrit.Sts2.Core.Saves;

namespace HumanPlayRecorder;

/// <summary>A saved multiplayer run with AI seats resumes only through AI teammates: its AI seats rejoin the load
/// lobby by MultiplayerAi.RejoinSavedAi. Where AiTeammates is off on this game build, the host is told why and the
/// run is not loaded, instead of a load lobby that waits forever for seats no one plays. Installed by MainMenu.</summary>
internal static class SavedAiRunGuard
{
    internal static void Install(GamePatcher harmony) =>
        harmony.Patch(AccessTools.Method(typeof(NMultiplayerSubmenu), nameof(NMultiplayerSubmenu.StartHost), [typeof(SerializableRun)]),
            prefix: new HarmonyMethod(typeof(SavedAiRunGuard), nameof(BeforeHostSavedRun)));

    internal static bool Refuses(SerializableRun run) =>
        (!GameFeatures.Enabled(GameFeature.AiTeammates) || !GameBuild.PolicyEnabled) &&
        run.Players.Any(player => MultiplayerAi.IsAi(player.NetId));

    static bool BeforeHostSavedRun(SerializableRun run)
    {
        if (!Refuses(run)) return true;
        Godot.GD.Print("[HumanPlayRecorder] saved multiplayer run with AI teammates not loaded: AiTeammates is off on " +
            "this game build: " + string.Join("; ", GameFeatures.Reasons(GameFeature.AiTeammates)));
        FirstLaunchNotice.ShowShortNote(Settings.UiText.Get("mod_name"), Settings.UiText.Get("mp_ai_saved_run_unavailable"));
        return false;
    }
}
