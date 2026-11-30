namespace HumanPlayRecorder.Ai;

/// <summary>Bounds one AI seat's wait so that no seat can hold a multiplayer run. It is driven by progress, not by
/// errors: <c>pending</c> names what the game waits for from the seat together with the state that changes when the
/// seat moves on, and any change of it starts the seat afresh. While it stays the same, the seat's step (its advice
/// and its regular fallback) runs every frame; a step that throws is retried <c>attempts</c> times
/// <c>retryDelay</c> apart. Once the step has thrown <c>attempts</c> times or the pending wait has not moved for
/// <c>stallAfter</c>, whether the step threw, did nothing, or started work that never finishes, the seat's final
/// default runs, up to <c>attempts</c> times <c>retryDelay</c> apart, and then the last resort, once. With no final
/// default, or one that throws, the last resort runs at once. A seat the game does not wait for (null) is
/// forgotten. While <c>held</c> (a human still owes the run input) every clock of the seat stands still: its step
/// keeps running, within its retries, but nothing escalates, and the clocks resume where they stood once the hold
/// ends. Each seat escalates on its own.</summary>
public sealed class AiFallbackEscalation(int attempts, long retryDelay, long stallAfter)
{
    sealed class Wait(object pending, long since)
    {
        public readonly object Pending = pending;
        public long Since = since;
        public long? HeldAt;
        public int Failures, Finals;
        public long RetryAt, FinalAt;
        public string Cause = "no progress";
        public bool LastResort;
    }
    readonly Dictionary<object, Wait> waits = new();

    /// <summary>Runs one frame of the seat. Returns a line to log when it failed or escalated, or null.</summary>
    public string? Run(object seat, object? pending, bool held, long now, Action step, Func<Action?> final, Action<string> lastResort)
    {
        if (pending is null) { waits.Remove(seat); return null; }
        if (!waits.TryGetValue(seat, out var wait) || !Equals(wait.Pending, pending)) waits[seat] = wait = new(pending, now);
        if (wait.LastResort) return null;
        if (held) wait.HeldAt ??= now;
        else if (wait.HeldAt is { } heldAt) {
            long paused = now - heldAt;
            wait.Since += paused;
            if (wait.RetryAt > heldAt) wait.RetryAt += paused;
            if (wait.FinalAt > heldAt) wait.FinalAt += paused;
            wait.HeldAt = null;
        }
        if (wait.Failures < attempts && (held || now - wait.Since < stallAfter)) {
            if (wait.Failures > 0 && now < wait.RetryAt) return null;
            try {
                step();
                wait.Failures = 0;
                return null;
            } catch (Exception error) {
                wait.Failures++;
                wait.RetryAt = now + retryDelay;
                wait.Cause = error.GetType().Name + ": " + error.Message;
                return $"failed {wait.Failures}/{attempts}" + (wait.Failures < attempts ? ", retry later" : "") + ": " + wait.Cause;
            }
        }
        if (held || now < wait.FinalAt) return null;
        wait.FinalAt = now + retryDelay;
        string cause = wait.Failures >= attempts ? wait.Cause : "no progress";
        if (wait.Finals >= attempts) return Resort(wait, lastResort, $"{attempts} final defaults did not help: {cause}");
        wait.Finals++;
        try {
            if (final() is not { } fallback) return Resort(wait, lastResort, "no final default: " + cause);
            fallback();
            return $"took final default {wait.Finals}/{attempts}: {cause}";
        } catch (Exception finalError) {
            return Resort(wait, lastResort, $"final default failed ({finalError.GetType().Name}: {finalError.Message}) after: {cause}");
        }
    }

    static string Resort(Wait wait, Action<string> lastResort, string reason)
    {
        wait.LastResort = true;
        lastResort(reason);
        return "took the last resort: " + reason;
    }

    public void Clear() => waits.Clear();
}
