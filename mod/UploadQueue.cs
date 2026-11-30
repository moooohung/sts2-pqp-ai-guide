using System.IO.Compression;
using System.Net;
using System.Net.Http.Headers;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace HumanPlayRecorder;

public sealed record UploadReceipt(string schema, string action_schema, string catbox_url,
    string sha256, long bytes, string game_version, string game_dll_sha256,
    string character, int ascension, int party_size, EnvironmentMod[]? active_mods=null,
    string? vanilla_fingerprint=null,string? decision=null,PatchAuditSummary? patch_audit=null,
    // Replay fields (ReplayLinks): omitted, not null, so older receipts keep their exact bytes.
    [property: System.Text.Json.Serialization.JsonIgnore(Condition=System.Text.Json.Serialization.JsonIgnoreCondition.WhenWritingNull)] string? owner=null,
    [property: System.Text.Json.Serialization.JsonIgnore(Condition=System.Text.Json.Serialization.JsonIgnoreCondition.WhenWritingNull)] bool? public_replay=null,
    // Sharing choices (UploadPolicy): training = the player agreed that the recording may train the AI,
    // replay = the run may be listed in the player's replays. Always present on new receipts.
    [property: System.Text.Json.Serialization.JsonIgnore(Condition=System.Text.Json.Serialization.JsonIgnoreCondition.WhenWritingNull)] bool? training=null,
    [property: System.Text.Json.Serialization.JsonIgnore(Condition=System.Text.Json.Serialization.JsonIgnoreCondition.WhenWritingNull)] bool? replay=null,
    // Multiplayer runs: every participant's own install uploads its own recording and receipt. run = the
    // recording's shared run id, seat = this install's seat. The server counts the run only when all seats
    // have their own agreeing receipt; nothing the game or the host says about other players is trusted.
    [property: System.Text.Json.Serialization.JsonIgnore(Condition=System.Text.Json.Serialization.JsonIgnoreCondition.WhenWritingNull)] string? run=null,
    [property: System.Text.Json.Serialization.JsonIgnore(Condition=System.Text.Json.Serialization.JsonIgnoreCondition.WhenWritingNull)] int? seat=null,
    // When the recorded run began (unix seconds). After "delete all" the server refuses receipts of runs that
    // began before the deletion, so one still in flight cannot bring deleted data back.
    [property: System.Text.Json.Serialization.JsonIgnore(Condition=System.Text.Json.Serialization.JsonIgnoreCondition.WhenWritingNull)] long? started=null);

// A run's recording goes up when the player allowed training OR keeps replay saving on; both off
// means nothing leaves the PC. Training consent alone decides whether the server may train on it.
public static class UploadPolicy
{
    public static bool Allowed(bool training,bool replay)=>training||replay;
    // The receipt for the player's current choices; null while there is no durable install key,
    // because an upload nobody can delete is not made.
    public static UploadReceipt? Stamp(UploadReceipt r,string? owner,bool publicChoice,bool training,bool replay)
    {
        var flagged=Flags(r with{public_replay=publicChoice?true:null},training,replay);
        if(flagged is {training:false,replay:false})return flagged;
        return owner is null?null:flagged with{owner=owner};
    }
    // A replay link is announced only for a listed replay of this install.
    public static bool Announces(UploadReceipt r,string? installOwner)=>
        r.replay!=false&&r.owner is not null&&r.owner==installOwner;
    // The owner key hash stays on every receipt so "delete all my data" reaches uploads that are not
    // listed; an unlisted replay carries no public choice. A multiplayer run leaves the PC only while
    // this player's training consent still stands (PartyConsent).
    public static UploadReceipt Flags(UploadReceipt r,bool training,bool replay)
    {
        if(r.party_size>1&&!training)replay=false;
        return r with{training=training,replay=replay,public_replay=replay?r.public_replay:null};
    }
}

public static class UploadMetadata
{
    public const int MaxPatches=16384;
    public static string Seed(string seed)
    {
        if(!ulong.TryParse(seed,System.Globalization.NumberStyles.None,System.Globalization.CultureInfo.InvariantCulture,out var n)||
            n.ToString(System.Globalization.CultureInfo.InvariantCulture)!=seed)throw new ArgumentException("numeric_seed");
        return seed;
    }
    static void Text(string value,int bytes)
    {
        if(string.IsNullOrEmpty(value)||value.IndexOfAny(['\r','\n','\0'])>=0||
            new UTF8Encoding(false,true).GetByteCount(value)>bytes)throw new ArgumentException("metadata_limit");
    }
    public static void Validate(EnvironmentMod[] mods,PatchAuditEntry[]? patches)
    {
        if(mods.Length>128||mods.Select(m=>m.id).Distinct(StringComparer.Ordinal).Count()!=mods.Length)
            throw new ArgumentException("metadata_mods");
        foreach(var m in mods){Text(m.id,128);Text(m.version,128);}
        if(patches is null)return;
        if(patches.Length>MaxPatches)throw new ArgumentException("metadata_patches");
        foreach(var p in patches)
        {
            Text(p.mod_id,128);Text(p.method,2048);
            if(p.kind is not ("prefix" or "postfix" or "transpiler" or "finalizer"))
                throw new ArgumentException("metadata_patch_kind");
        }
    }
    // A recording of the verified build is "trainable" against the shipped vanilla catalog. One of another build is
    // "unverified": its fingerprint is that build's loaded catalog (VanillaContent.Baseline), and the server stores
    // and shows it but keeps it out of training until it has verified that build and its clean fingerprint (also
    // when a later mod release has since verified the build the recording was made on).
    public static bool Admissible(string? decision,string? fingerprint,string? gameHash)=>decision switch{
        "trainable"=>gameHash==GameBuild.Sha256&&fingerprint==GameBuild.VanillaFingerprint,
        "unverified"=>Hex64(gameHash)&&Hex64(fingerprint),
        _=>false};
    static bool Hex64(string? value)=>value is {Length:64}&&value.All(c=>c is >= '0' and <= '9' or >= 'a' and <= 'f');
    public static EnvironmentMod[] Mods(RunPayload p)=>p.environment_mods??
        p.active_mods.Select(m=>new EnvironmentMod(m.id,m.version)).Distinct().OrderBy(m=>m.id,StringComparer.Ordinal).ToArray();
    public static void Receipt(UploadReceipt r)
    {
        if(r.active_mods is null||r.schema is not ("sts2-human-run-v1" or "sts2-human-run-v2" or S2hrCodec.ContainerSchema)||!RecordingFormat.KnownActionSchema(r.action_schema)||
            !Admissible(r.decision,r.vanilla_fingerprint,r.game_dll_sha256)||
            r.ascension is <0 or >10||r.party_size is <1 or >4||
            r.bytes is <1 or >16777216+65536||
            !UploadQueue.RecordingURL(r.catbox_url,r.sha256)||
            !Regex.IsMatch(r.character,@"\A[A-Z][A-Z0-9_.-]{0,255}\z")||
            !Regex.IsMatch(r.sha256,@"\A[0-9a-f]{64}\z")||
            (r.owner is not null&&!Regex.IsMatch(r.owner,@"\A[0-9a-f]{64}\z"))||
            r.public_replay==false||
            (r.training==false&&r.replay==false)||(r.replay==false&&r.public_replay==true)||
            // A party receipt is the sender's own "yes": run and seat come together, and only for a party.
            r.started is <1||
            (r.party_size>1)!=(r.run is not null)||(r.run is null)!=(r.seat is null)||
            (r.run is not null&&(!Regex.IsMatch(r.run,@"\A[0-9a-f]{64}\z")||r.seat is <0||r.seat>=r.party_size||
                r.owner is null||r.training!=true)))throw new ArgumentException("receipt_schema");
        Validate(r.active_mods??[],null);
        Text(r.game_version,128);Text(r.character,256);
        if(r.patch_audit is not {} a||a.entries<0||a.entries>MaxPatches||
            a.prefix<0||a.postfix<0||a.transpiler<0||a.finalizer<0||
            (long)a.entries!=(long)a.prefix+a.postfix+a.transpiler+a.finalizer||
            a.sha256.Length!=64||a.sha256.Any(c=>c is not (>= '0' and <= '9' or >= 'a' and <= 'f')))
            throw new ArgumentException("metadata_audit");
        if(JsonSerializer.SerializeToUtf8Bytes(r).Length>16384)throw new ArgumentException("receipt_limit");
    }
}

// The gzip of a v3 upload. The same input gives the same bytes in any process of the same runtime: a fixed
// RFC 1952 header (no name, no time, XFL 0, OS 255), one deflate stream at a fixed level, CRC-32 and length.
// An attempt repeated after a crash therefore names the same content-addressed server copy.
internal static class StableGzip
{
    static readonly uint[] Table = MakeTable();
    static uint[] MakeTable()
    {
        var table = new uint[256];
        for (uint i = 0; i < 256; i++)
        {
            uint c = i;
            for (int k = 0; k < 8; k++) c = (c & 1) != 0 ? 0xEDB88320u ^ (c >> 1) : c >> 1;
            table[i] = c;
        }
        return table;
    }
    public static byte[] Compress(byte[] plain, CompressionLevel level = CompressionLevel.SmallestSize)
    {
        using var output = new MemoryStream();
        output.Write([0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff]);
        using (var deflate = new DeflateStream(output, level, leaveOpen: true))
            deflate.Write(plain);
        uint crc = 0xFFFFFFFFu;
        foreach (byte b in plain) crc = Table[(crc ^ b) & 0xff] ^ (crc >> 8);
        Span<byte> trailer = stackalloc byte[8];
        System.Buffers.Binary.BinaryPrimitives.WriteUInt32LittleEndian(trailer, ~crc);
        System.Buffers.Binary.BinaryPrimitives.WriteUInt32LittleEndian(trailer[4..], (uint)plain.Length);
        output.Write(trailer);
        return output.ToArray();
    }
}

// Catbox multipart upload (no Catbox account), followed by a small durable receipt. When Catbox refuses or
// cannot be reached, the gzip goes to sts.pqp.me, which keeps it under its SHA-256.
// No API keys, userhash, cookies, credentials, redirects, or file fetches.
public sealed class UploadQueue : IAsyncDisposable
{
    // The uncompressed JSON cap is the binding one: sts.pqp.me rejects a recording whose gzip body
    // inflates past 16 MiB (humanRecordingRawCap), and its gzip wire cap (16 MiB + 64 KiB) is never
    // the tighter limit below that. Larger runs stay local as .oversize.
    public const int MaxBodyBytes = 16_777_216;
    public const string UserAgent = "HumanPlayRecorder/0.1.0";
    public string? LastDiagnostic {get;private set;}
    public Action? CapacityWarning { get; set; }
    // Called on the worker after the server accepted a receipt (replay notice).
    public Action<UploadReceipt>? Accepted {get;set;}
    // Restates the player's current choices on every receipt before it is used, new or saved: replay
    // fields, owner key, training and replay flags. Null holds the upload (no durable owner key yet).
    public Func<UploadReceipt,UploadReceipt?>? StampReceipt {get;set;}
    // False once the player has switched all sharing off: nothing is stored, sent or kept queued.
    public Func<bool>? Allowed {get;set;}
    sealed class ChoicesChanged:Exception;
    sealed class HoldEnded:Exception;
    sealed class DirectorySync
    {
        public readonly SemaphoreSlim Gate = new(1, 1);
        public volatile CancellationTokenSource? Inflight;
        public int CancelPending;
        // The attempt token a sharing-choice change cancelled, so that attempt ends as "choices changed".
        public volatile CancellationTokenSource? CancelledForChoices;
    }
    static readonly System.Collections.Concurrent.ConcurrentDictionary<string, DirectorySync> DirectoryLocks =
        new(StringComparer.OrdinalIgnoreCase);
    static int choicesChanging;
    bool ChoicesChanging => Volatile.Read(ref dirSync.CancelPending) > 0 || Volatile.Read(ref choicesChanging) > 0;
    // Called synchronously before a new sharing choice is installed (SharingSettings, ReplayLinks): every attempt
    // in progress is cancelled at once, and none starts or passes Recheck until the returned scope is disposed
    // after the choice is installed. A request sent before this call is the same case as in the published build.
    internal static IDisposable BeginChoicesChange()
    {
        Interlocked.Increment(ref choicesChanging);
        try
        {
            foreach (var sync in DirectoryLocks.Values)
            {
                if (sync.Inflight is not { } inflight) continue;
                sync.CancelledForChoices = inflight;
                // A failing cancellation callback does not undo the cancellation, and it must not stop the other
                // attempts from being cancelled or the player's choice from being saved.
                try { inflight.Cancel(); }
                catch (ObjectDisposedException) { }
                catch (AggregateException e)
                { Console.Error.WriteLine("[HumanPlayRecorder] cancellation callback failed: " + e.InnerException?.GetType().Name); }
            }
            return new ChoicesChangeScope();
        }
        catch
        {
            Interlocked.Decrement(ref choicesChanging);
            throw;
        }
    }
    sealed class ChoicesChangeScope : IDisposable
    {
        int disposed;
        public void Dispose() { if (Interlocked.Exchange(ref disposed, 1) == 0) Interlocked.Decrement(ref choicesChanging); }
    }
    // A cancelled token must never reach the transport: nothing is sent once the attempt is cancelled.
    Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken ct)
    {
        ct.ThrowIfCancellationRequested();
        return client.SendAsync(request, HttpCompletionOption.ResponseHeadersRead, ct);
    }
    readonly DirectorySync dirSync;
    SemaphoreSlim gate => dirSync.Gate;
    // Tests only: called at every boundary between two disk changes or network calls, with the boundary's name.
    // The kill test stops the process inside it.
    internal Action<string>? CrashPointForTest { get; set; }
    internal Func<byte[], byte[]>? EncodeOverrideForTest { get; set; }
    internal CompressionLevel? V3CompressionLevelForTest { get; set; }
    void CrashPoint(string point) => CrashPointForTest?.Invoke(point);
    static bool SameChoices(UploadReceipt a,UploadReceipt b)=>
        a.training==b.training&&a.replay==b.replay&&a.owner==b.owner&&a.public_replay==b.public_replay;
    string JsonBodyPath(string runId) => Path.Combine(directory, runId + ".json");
    string OversizeBodyPath(string runId) => Path.Combine(directory, runId + ".json.oversize");
    // When both <id>.json and <id>.json.oversize exist, neither is moved, uploaded or deleted automatically,
    // whatever their sizes; only the player's per-run delete and Delete All remove them.
    bool HasBodyCollision(string runId) =>
        File.Exists(JsonBodyPath(runId)) && File.Exists(OversizeBodyPath(runId));
    // Right before each network step: the receipt must carry exactly what the player allows now. One that
    // does not (saved earlier, or built before the choices changed) is restated with the current flags, in
    // place when it is already on disk, and never sent with the old ones; its recording is not uploaded again.
    // Nothing allowed any more, or a multiplayer run whose training consent is gone, drops an ordinary run
    // (never a .json.oversize body); with no durable install key the run is held.
    // A multiplayer run must also still be inside its party hold (holdEnd; MaxValue for a solo run): past it
    // nothing more is sent, the file is kept and nothing is marked. The next scan applies the published expiry
    // to an ordinary file; an oversize file stays listed.
    async Task<UploadReceipt> Recheck(UploadReceipt receipt,string runId,string receiptPath,bool onDisk,bool isOversize,DateTimeOffset holdEnd,CancellationToken ct)
    {
        if(ChoicesChanging||HasBodyCollision(runId))throw new ChoicesChanged();
        if(now()>=holdEnd)throw new HoldEnded();
        if(Allowed?.Invoke()==false){if(!isOversize)PurgeOrdinary(runId);throw new ChoicesChanged();}
        if(StampReceipt is not {} stamp)return receipt;
        if(stamp(receipt) is not {} current)throw new ChoicesChanged();
        if(SameChoices(receipt,current))return receipt;
        if(current is {training:false,replay:false}){if(!isOversize)PurgeOrdinary(runId);throw new ChoicesChanged();}
        UploadMetadata.Receipt(current);
        if(onDisk)await budget.FillReceiptAsync(receiptPath,JsonSerializer.SerializeToUtf8Bytes(current),ct);
        return current;
    }
    // Removes an ordinary (<id>.json) run and its own published companions only.
    // No automatic path ever deletes, renames, or marks a .json.oversize body.
    void PurgeOrdinary(string runId, bool includeRejected = false)
    {
        if (File.Exists(OversizeBodyPath(runId))) return;
        deadlines.Remove(runId);
        string path = JsonBodyPath(runId);
        ReadOnlySpan<string> companions = includeRejected
            ? [path, path + ".receipt", path + ".rejected", path + ".receipt.rejected"]
            : [path, path + ".receipt"];
        foreach (string file in companions)
            if (File.Exists(file)) File.Delete(file);
        budget.DeleteAcknowledgedJournal(runId);
    }
    // Pre-filter only: streams the root JSON object in a pooled buffer (capped by MaxHoldScanBytes and
    // MaxHoldTokenBytes) to read party_size, started_at, and ended_at while rejecting any duplicate top-level
    // member or unreadable/malformed input with null. Null never skips an eligible file or decides an upload:
    // callers leave the file untouched and defer to AttemptAsync's full typed check.
    const long MaxHoldScanBytes = 209_715_200L;
    const int MaxHoldTokenBytes = 262_144;
    internal static (int PartySize, DateTimeOffset? Started, DateTimeOffset? Ended)? ReadHoldFields(string path, out long bytesRead)
    {
        bytesRead = 0;
        byte[] buffer = System.Buffers.ArrayPool<byte>.Shared.Rent(65536);
        try
        {
            using var stream = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete, bufferSize: 1);
            if (stream.Length > MaxHoldScanBytes) return null;
            var state = new JsonReaderState();
            var seenTop = new HashSet<string>(StringComparer.Ordinal);
            int leftover = 0;
            bool startedRoot = false, finishedRoot = false;
            int pending = 0; // 1 = party_size, 2 = started_at, 3 = ended_at
            int? party = null;
            DateTimeOffset? started = null, ended = null;
            while (true)
            {
                int read = stream.Read(buffer, leftover, buffer.Length - leftover);
                bytesRead += read;
                if (bytesRead > MaxHoldScanBytes) return null;
                int available = leftover + read;
                bool isFinal = read == 0;
                if (finishedRoot)
                {
                    for (int i = 0; i < available; i++)
                        if (buffer[i] is not ((byte)' ' or (byte)'\t' or (byte)'\r' or (byte)'\n')) return null;
                    if (isFinal) return party is { } known && started is not null ? (known, started, ended) : null;
                    leftover = 0;
                    continue;
                }
                var reader = new Utf8JsonReader(buffer.AsSpan(0, available), isFinal, state);
                while (reader.Read())
                {
                    if (!startedRoot)
                    {
                        if (reader.TokenType != JsonTokenType.StartObject) return null;
                        startedRoot = true;
                        continue;
                    }
                    if (pending != 0)
                    {
                        int field = pending;
                        pending = 0;
                        if (field == 1)
                        {
                            if (reader.TokenType == JsonTokenType.Number && reader.TryGetInt32(out int sz) && sz is >= 1 and <= 4) party = sz;
                            else return null;
                        }
                        else if (field == 2)
                        {
                            if (reader.TokenType == JsonTokenType.String && DateTimeOffset.TryParse(reader.GetString(),
                                System.Globalization.CultureInfo.InvariantCulture, System.Globalization.DateTimeStyles.AssumeUniversal, out var st)) started = st;
                            else return null;
                        }
                        else
                        {
                            if (reader.TokenType == JsonTokenType.Null) ended = null;
                            else if (reader.TokenType == JsonTokenType.String && DateTimeOffset.TryParse(reader.GetString(),
                                System.Globalization.CultureInfo.InvariantCulture, System.Globalization.DateTimeStyles.AssumeUniversal, out var et)) ended = et;
                            else return null;
                        }
                        continue;
                    }
                    if (reader.CurrentDepth == 0 && reader.TokenType == JsonTokenType.EndObject)
                    {
                        finishedRoot = true;
                        int afterObj = (int)reader.BytesConsumed;
                        for (int i = afterObj; i < available; i++)
                            if (buffer[i] is not ((byte)' ' or (byte)'\t' or (byte)'\r' or (byte)'\n')) return null;
                        if (isFinal) return party is { } known && started is not null ? (known, started, ended) : null;
                        leftover = 0;
                        break;
                    }
                    if (reader.CurrentDepth == 1 && reader.TokenType == JsonTokenType.PropertyName)
                    {
                        string key = reader.GetString()!;
                        if (!seenTop.Add(key)) return null;
                        if (key == "party_size") pending = 1;
                        else if (key == "started_at") pending = 2;
                        else if (key == "ended_at") pending = 3;
                    }
                }
                if (finishedRoot) continue;
                if (isFinal) return null;
                state = reader.CurrentState;
                int consumed = (int)reader.BytesConsumed;
                leftover = available - consumed;
                if (leftover == buffer.Length)
                {
                    if (buffer.Length >= MaxHoldTokenBytes) return null;
                    byte[] grown = System.Buffers.ArrayPool<byte>.Shared.Rent(Math.Min(buffer.Length * 2, MaxHoldTokenBytes));
                    Buffer.BlockCopy(buffer, 0, grown, 0, leftover);
                    System.Buffers.ArrayPool<byte>.Shared.Return(buffer);
                    buffer = grown;
                }
                else if (leftover > 0 && consumed > 0)
                {
                    Buffer.BlockCopy(buffer, consumed, buffer, 0, leftover);
                }
            }
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or JsonException or InvalidOperationException) { return null; }
        finally { System.Buffers.ArrayPool<byte>.Shared.Return(buffer); }
    }
    static (int PartySize, DateTimeOffset? Started, DateTimeOffset? Ended)? ReadHoldFields(string path) => ReadHoldFields(path, out _);
    static int? TryReadPartySize(string path) => ReadHoldFields(path)?.PartySize;
    // An oversize multiplayer recording may be uploaded only while an ordinary pending file of the same run would
    // still be held: until ended_at + PartyHold, the published rule from the same clock. After that the ordinary
    // file is deleted; the oversize file is not: it is never uploaded again, sends no request, and stays
    // .json.oversize, listed for the player to delete. A solo recording has no such end.
    // Read once per file (its length and last-write time name the file an entry was read from).
    readonly System.Collections.Concurrent.ConcurrentDictionary<string,(int PartySize,DateTimeOffset? Started,DateTimeOffset End,long Length,long Written)> oversizeHolds=new(StringComparer.Ordinal);
    // A refusal of an oversize upload (400/413/422 to its v3 body or receipt, or a refused party) is not final:
    // while the file may still be uploaded at all it is tried again, at most once in 24 hours. The clock is the
    // last-write time of the published marker (incomplete/<id>.jsonl.server_rejected), renewed by each refusal.
    static readonly TimeSpan RefusedRetry = TimeSpan.FromHours(24);
    static int unverifiedRefusalLogged;
    bool OversizeRefusedRecently(string runId) =>
        budget.ServerRejectedAtUtc(runId) is {} at && now() - new DateTimeOffset(at, TimeSpan.Zero) < RefusedRetry;
    void RefuseOversize(string runId) => budget.MarkServerRejected(runId, now().UtcDateTime);
    (int PartySize, DateTimeOffset? Started, DateTimeOffset End)? GetOversizeHold(string runId)
    {
        var info = new FileInfo(OversizeBodyPath(runId));
        if (!info.Exists) { oversizeHolds.TryRemove(runId, out _); return null; }
        var identity = (info.Length, info.LastWriteTimeUtc.Ticks);
        if (!oversizeHolds.TryGetValue(runId, out var known) || (known.Length, known.Written) != identity)
        {
            // A file that cannot be read is left to the attempt, which fails on it as on any corrupt body.
            if (ReadHoldFields(info.FullName) is not { } fields) return null;
            var end = fields.PartySize > 1
                ? (fields.Ended ?? new DateTimeOffset(info.LastWriteTimeUtc, TimeSpan.Zero)) + PartyHold
                : DateTimeOffset.MaxValue;
            known = (fields.PartySize, fields.Started, end, identity.Length, identity.Item2);
            oversizeHolds[runId] = known;
        }
        return (known.PartySize, known.Started, known.End);
    }
    bool OversizeEligibleForScan(string runId)
    {
        if (Allowed?.Invoke() == false) return false;
        if (GetOversizeHold(runId) is not { } hold) return true;
        if (now() >= hold.End) return false;
        if (hold.Started is { } st && st.ToUnixTimeSeconds() <= Barrier()) return false;
        if (StampReceipt is { } stamp &&
            (stamp(ConsentProbeReceipt(hold.PartySize)) is not { } s || s is { training: false, replay: false }))
            return false;
        return true;
    }
    static UploadReceipt ConsentProbeReceipt(int partySize) =>
        new("sts2-human-run-v2", RecordingFormat.ActionSchema, "", new string('0', 64), 1, "", "", "IRONCLAD", 0, partySize);
    static readonly Regex QueuedFile=new(@"\A([0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12})\.json",RegexOptions.CultureInvariant);
    // The player's choices changed: stop the attempt in progress and bring ordinary queued files and staged
    // handoffs in line. A saved receipt that no longer matches is restated in place with the current flags
    // (training=false after a withdrawal) without uploading its recording again; an ordinary multiplayer run
    // whose training consent is gone, or any ordinary run once nothing is allowed, is purged. Oversize bodies
    // (.json.oversize) and collided run ids are never deleted, renamed, or marked automatically.
    public async Task ApplyChoicesAsync()
    {
        Interlocked.Increment(ref dirSync.CancelPending);
        try{dirSync.Inflight?.Cancel();}catch(ObjectDisposedException){}
        try
        {
            await Task.Run(async () =>
            {
                await gate.WaitAsync().ConfigureAwait(false);
                try
                {
                    bool none=Allowed?.Invoke()==false;
                    string incomplete=Path.Combine(budget.Root,"incomplete");
                    if(Directory.Exists(incomplete))
                    {
                        string suffix="."+Path.GetFileName(directory)+".payload";
                        foreach(string durable in Directory.GetFiles(incomplete,"*.jsonl"+suffix))
                        {
                            string journal=durable[..^suffix.Length];
                            string stagedId=Path.GetFileNameWithoutExtension(journal);
                            if(!LocalStorageBudget.IsRunId(stagedId))continue;
                            if(HasBodyCollision(stagedId)||File.Exists(OversizeBodyPath(stagedId)))continue;
                            if(!none)
                            {
                                if(StampReceipt is not {} stampStaged||TryReadPartySize(durable) is not {} ps||
                                   stampStaged(ConsentProbeReceipt(ps)) is not {training:false,replay:false})
                                    continue;
                            }
                            try{budget.OpenJournal(journal);}catch(IOException){continue;}
                            try
                            {
                                File.Delete(durable);
                                if(!File.Exists(JsonBodyPath(stagedId)))
                                    budget.DeleteAcknowledgedJournal(stagedId);
                            }
                            finally{budget.CloseJournal(journal);}
                        }
                    }
                    if(!Directory.Exists(directory))return;
                    var purged=new HashSet<string>(StringComparer.Ordinal);
                    foreach(var file in Directory.GetFiles(directory,"*.json*"))
                    {
                        if(QueuedFile.Match(Path.GetFileName(file)) is not {Success:true} queued)continue;
                        string runId=queued.Groups[1].Value;
                        if(purged.Contains(runId)||HasBodyCollision(runId)||File.Exists(OversizeBodyPath(runId)))continue;
                        if(none){PurgeOrdinary(runId, includeRejected: true);purged.Add(runId);continue;}
                        if(!file.EndsWith(".json.receipt",StringComparison.Ordinal))continue;
                        UploadReceipt? saved=null;
                        try{saved=JsonSerializer.Deserialize<UploadReceipt>(File.ReadAllBytes(file));}catch(JsonException){}
                        if(saved is null||StampReceipt?.Invoke(saved) is not {} current||SameChoices(saved,current))continue;
                        if(current is {training:false,replay:false}){PurgeOrdinary(runId);purged.Add(runId);continue;}
                        await budget.FillReceiptAsync(file,JsonSerializer.SerializeToUtf8Bytes(current));
                    }
                    if(!none&&StampReceipt is {} stampBody)
                    {
                        foreach(var file in Directory.GetFiles(directory,"*.json"))
                        {
                            if(QueuedFile.Match(Path.GetFileName(file)) is not {Success:true} queued)continue;
                            string runId=queued.Groups[1].Value;
                            if(purged.Contains(runId)||HasBodyCollision(runId)||File.Exists(OversizeBodyPath(runId)))continue;
                            if(TryReadPartySize(file) is {} ps&&
                               stampBody(ConsentProbeReceipt(ps)) is {training:false,replay:false})
                            {
                                PurgeOrdinary(runId);
                                purged.Add(runId);
                            }
                        }
                    }
                }
                finally{gate.Release();}
            }).ConfigureAwait(false);
        }
        catch(Exception e) when(e is IOException or UnauthorizedAccessException or ObjectDisposedException)
        {
            Console.Error.WriteLine("[HumanPlayRecorder] queue purge failed: "+e.GetType().Name);
        }
        finally{Interlocked.Decrement(ref dirSync.CancelPending);}
    }
    // "Delete all my data" on this install: stops the attempt in progress, removes everything queued for
    // upload and refuses, from now on, every run that began at or before `at`. A run still being played
    // is never queued; the server applies the same cutoff to anything already in flight.
    public async Task PurgeAllAsync(DateTimeOffset at)
    {
        Interlocked.Increment(ref dirSync.CancelPending);
        try{dirSync.Inflight?.Cancel();}catch(ObjectDisposedException){}
        try
        {
            await gate.WaitAsync().ConfigureAwait(false);
            try
            {
                Directory.CreateDirectory(directory);
                barrier=Math.Max(Barrier(),at.ToUnixTimeSeconds());
                File.WriteAllText(BarrierPath+".partial",barrier.ToString(System.Globalization.CultureInfo.InvariantCulture));
                File.Move(BarrierPath+".partial",BarrierPath,true);
                foreach(var file in Directory.GetFiles(directory,"*.json*"))
                {
                    if(QueuedFile.Match(Path.GetFileName(file)) is not {Success:true} queued)continue;
                    File.Delete(file);
                    budget.DeleteAcknowledgedJournal(queued.Groups[1].Value);
                }
                await budget.DeleteAllJournalsAsync();
            }
            finally{gate.Release();}
        }
        finally{Interlocked.Decrement(ref dirSync.CancelPending);}
    }
    internal bool IsAt(string path)=>Path.GetFullPath(path)==Path.GetFullPath(directory);
    string BarrierPath=>Path.Combine(directory,".delete-barrier");
    long barrier=-1;
    // Unix seconds of the latest "delete all" on this install (0 when never).
    long Barrier()
    {
        barrier=Math.Max(barrier,File.Exists(BarrierPath)&&long.TryParse(File.ReadAllText(BarrierPath),System.Globalization.NumberStyles.None,
            System.Globalization.CultureInfo.InvariantCulture,out var saved)?saved:0);
        return barrier;
    }
    static long StartedUnix(RunPayload p)=>DateTimeOffset.Parse(p.started_at,System.Globalization.CultureInfo.InvariantCulture,
        System.Globalization.DateTimeStyles.AssumeUniversal).ToUnixTimeSeconds();
    DateTimeOffset EndedAt(RunPayload p,string path)=>
        DateTimeOffset.TryParse(p.ended_at,System.Globalization.CultureInfo.InvariantCulture,System.Globalization.DateTimeStyles.AssumeUniversal,out var ended)?
            ended:new DateTimeOffset(File.GetLastWriteTimeUtc(path),TimeSpan.Zero);
    DateTimeOffset HoldEnd(RunPayload p,string path)=>p.party_size>1?EndedAt(p,path)+PartyHold:DateTimeOffset.MaxValue;
    bool HoldOver(RunPayload p,string path)=>now()>=HoldEnd(p,path);
    // The hold ends a run on its own clock: neither a retry back-off nor a server Retry-After defers it. Called
    // under the gate before any schedule check, for one run or for everything queued.
    // Deadlines already read (run id -> when its hold ends; MaxValue for a run that is never held), so a sweep
    // deserializes a recording once, not on every scan. An entry is valid only for the file it was read from (its
    // length and last-write time): a file replaced under the same run id is read again. Used under the gate only.
    readonly Dictionary<string,(DateTimeOffset Deadline,long Length,long Written)> deadlines=new();
    bool ExpireHeld(string runId)
    {
        if (HasBodyCollision(runId)) { deadlines.Remove(runId); return false; }
        string path=Path.Combine(directory,runId+".json");
        var info=new FileInfo(path);
        if(!info.Exists||info.Length>MaxBodyBytes){deadlines.Remove(runId);return false;}
        var identity=(info.Length,info.LastWriteTimeUtc.Ticks);
        if(deadlines.TryGetValue(runId,out var known)&&(known.Length,known.Written)==identity&&now()<known.Deadline)return false;
        RunPayload? payload;
        try{payload=JsonSerializer.Deserialize<RunPayload>(File.ReadAllBytes(path),RecordingFormat.Json);}
        catch(JsonException){return false;}
        if(payload is null)return false;
        if(HoldOver(payload,path))
        {
            // Like an oversize body: past its hold no longer uploaded, but never deleted by age.
            if(KeptLocally(runId,payload)){deadlines[runId]=(DateTimeOffset.MaxValue,identity.Length,identity.Item2);return false;}
            PurgeOrdinary(runId);return true;
        }
        deadlines[runId]=(payload.party_size>1?EndedAt(payload,path)+PartyHold:DateTimeOffset.MaxValue,identity.Length,identity.Item2);
        return false;
    }
    // A run the server refused, or one from an unverified build it may refuse, is the player's local replay: no
    // age rule (the party hold) ever deletes it. Only the player's own deletions and withdrawn consent do.
    bool KeptLocally(string runId,RunPayload payload)=>
        budget.IsServerRejected(runId)||payload.training?.decision=="unverified";
    internal async Task ExpireHeldAsync(CancellationToken ct=default)
    {
        await gate.WaitAsync(ct).ConfigureAwait(false);
        try
        {
            if(!Directory.Exists(directory))return;
            var present=new HashSet<string>(StringComparer.Ordinal);
            foreach(var file in Directory.GetFiles(directory,"*.json"))
            {
                if(QueuedFile.Match(Path.GetFileName(file)) is not {Success:true} queued)continue;
                string runId=queued.Groups[1].Value;
                present.Add(runId);
                // One unreadable file (locked, being replaced) never stops the files after it.
                try{ExpireHeld(runId);}
                catch(Exception e) when(e is IOException or UnauthorizedAccessException)
                {
                    Console.Error.WriteLine("[HumanPlayRecorder] expiry check failed: "+e.GetType().Name);
                }
            }
            foreach(var gone in deadlines.Keys.Where(id=>!present.Contains(id)).ToList())deadlines.Remove(gone);
        }
        catch(Exception e) when(e is IOException or UnauthorizedAccessException)
        {
            Console.Error.WriteLine("[HumanPlayRecorder] expiry sweep failed: "+e.GetType().Name);
        }
        finally{gate.Release();}
    }
    // What the server last said about v3, in memory only and for at most PendingPoll. Only an explicit
    // "recording_formats" list is remembered. An answer without the list is never remembered: it means "not
    // advertised right now" for the attempt that asked, and the next attempt asks again.
    (bool Supported, DateTimeOffset CheckedAt)? serverCapability;
    // Null when the answer carries no list.
    static bool? ParseRecordingFormats(JsonElement root)
    {
        if(root.ValueKind!=JsonValueKind.Object)return null;
        if(!root.TryGetProperty("recording_formats",out var formats)||formats.ValueKind!=JsonValueKind.Array)return null;
        foreach(var item in formats.EnumerateArray())
            if(item.ValueKind==JsonValueKind.String&&item.GetString()=="v3")return true;
        return false;
    }
    void RecordCapability(bool supported) => serverCapability = (supported, now());
    // The answer only chooses a route and never deletes or marks anything. True: v3 is advertised. False: it is
    // not advertised right now (a list without it, no list, or any other answer), so a run of at most 16 MiB goes
    // as v2 exactly as the published build sends it and a larger one waits. Null: the server asked to wait
    // (429/503); the attempt ends and is repeated.
    async Task<bool?> ServerSupportsV3Async(CancellationToken ct)
    {
        if(serverCapability is { Supported: var cached, CheckedAt: var checkedAt } && now() - checkedAt < PendingPoll)
            return cached;
        serverCapability = null;
        CrashPoint("before_status_probe");
        using var request=new HttpRequestMessage(HttpMethod.Get,StatusEndpoint);
        using var response=await SendAsync(request,ct);
        CrashPoint("after_status_probe");
        Retry(response);
        if((int)response.StatusCode is 429 or 503)return null;
        if(response.StatusCode!=HttpStatusCode.OK)return false;
        try
        {
            using var reply=JsonDocument.Parse(await BoundedBody(response,ct));
            if(ParseRecordingFormats(reply.RootElement) is not {} listed)return false;
            RecordCapability(listed);
            return listed;
        }
        catch(JsonException){return false;}
    }
    enum RunClearance{Cleared,Pending,Refused,Unavailable}
    // The server's answer for this install's seat of the run; anything but a clear answer is "unavailable".
    async Task<RunClearance> ClearanceAsync(UploadReceipt receipt,CancellationToken ct)
    {
        CrashPoint("before_clearance");
        using var request=new HttpRequestMessage(HttpMethod.Post,RunEndpoint)
        {
            Content=new ByteArrayContent(JsonSerializer.SerializeToUtf8Bytes(new
                {run=receipt.run,seat=receipt.seat,party_size=receipt.party_size,owner=receipt.owner,started=receipt.started}))
        };
        request.Content.Headers.ContentType=new MediaTypeHeaderValue("application/json"){CharSet="utf-8"};
        using var response=await SendAsync(request,ct);
        CrashPoint("after_clearance");
        Retry(response);
        if(response.StatusCode!=HttpStatusCode.OK)return RunClearance.Unavailable;
        using var reply=JsonDocument.Parse(await BoundedBody(response,ct));
        if(ParseRecordingFormats(reply.RootElement) is {} cap)RecordCapability(cap);
        return reply.RootElement.ValueKind==JsonValueKind.Object&&reply.RootElement.TryGetProperty("state",out var state)&&state.ValueKind==JsonValueKind.String?
            state.GetString() switch{"cleared"=>RunClearance.Cleared,"pending"=>RunClearance.Pending,"refused"=>RunClearance.Refused,_=>RunClearance.Unavailable}:
            RunClearance.Unavailable;
    }
    public static readonly Uri Endpoint = new("https://sts.pqp.me/api/human-play/receipt");
    public static readonly Uri StatusEndpoint = new("https://sts.pqp.me/api/human-play/receipt-status");
    public static readonly Uri CatboxEndpoint = new("https://catbox.moe/user/api.php");
    public static readonly Uri RecordingEndpoint = new("https://sts.pqp.me/api/human-play/recording");
    // A multiplayer run asks here, before any byte of it leaves the PC, whether every seat has declared its
    // consent: the server answers cleared, pending or refused for the run.
    public static readonly Uri RunEndpoint = new("https://sts.pqp.me/api/human-play/receipt?kind=run");
    // A pending run (a player without the mod can never declare) is kept locally this long, then deleted;
    // the server drops an unfinished run after the same time.
    public static readonly TimeSpan PartyHold = TimeSpan.FromHours(72);
    static readonly TimeSpan PendingPoll = TimeSpan.FromMinutes(10);
    public const string ServerRecordingPrefix = "https://sts.pqp.me/api/human-play/recordings/";
    static readonly Regex CatboxURL = new(@"\Ahttps://files\.catbox\.moe/[A-Za-z0-9_-]{1,64}\.gz\z",
        RegexOptions.CultureInvariant);
    // A Catbox link, or the server's content-addressed copy of exactly these bytes.
    public static bool RecordingURL(string url,string sha256)=>
        CatboxURL.IsMatch(url)||Regex.IsMatch(sha256,@"\A[0-9a-f]{64}\z")&&url==ServerRecordingPrefix+sha256+".gz";
    readonly string directory;
    readonly HttpClient client;
    readonly LocalStorageBudget budget;
    readonly CancellationTokenSource stop = new();
    Task? worker;
    DateTimeOffset retryAfter;
    DateTimeOffset serverRetryAfter;
    readonly Func<DateTimeOffset> now;
    readonly Func<double> jitter;
    int failures;
    bool scheduleLoaded;
    string SchedulePath=>Path.Combine(directory,".upload-schedule.state");
    string? cursor;
    sealed record Schedule(DateTimeOffset next,int failures,string? cursor=null);
    public UploadQueue(string directory, HttpMessageHandler? handler = null, LocalStorageBudget? budget = null,
        Func<DateTimeOffset>? utcNow=null,Func<double>? jitter=null)
    {
        this.directory = directory;
        dirSync = DirectoryLocks.GetOrAdd(Path.GetFullPath(directory), _ => new DirectorySync());
        now=utcNow??(()=>DateTimeOffset.UtcNow);
        this.jitter=jitter??(()=>System.Random.Shared.NextDouble());
        this.budget = budget ?? new LocalStorageBudget(directory);
        client = new HttpClient(handler ?? new HttpClientHandler {
            AllowAutoRedirect = false, UseCookies = false, UseDefaultCredentials = false
        }) { Timeout = TimeSpan.FromSeconds(60) };
        client.DefaultRequestHeaders.UserAgent.ParseAdd(UserAgent);
    }
    public static string TransportDiagnostic(Exception error)
    {
        var parts=new List<string>();
        for(int i=0;i<4&&error is not null;i++,error=error.InnerException!)
        {
            // Never log arbitrary exception text (filesystem paths, user data,
            // or remote content). These are fixed .NET transport messages.
            string message=error.Message switch {
                "An error occurred while sending the request." or
                "The response ended prematurely. (ResponseEnded)" or
                "The response ended prematurely." or
                "The SSL connection could not be established, see inner exception." or
                "Unable to read data from the transport connection: An existing connection was forcibly closed by the remote host." or
                "An existing connection was forcibly closed by the remote host." => error.Message,
                _ => "[redacted: message may contain private data]"
            };
            parts.Add(error.GetType().Name+": "+message+
                (error is HttpRequestException h?"; error="+h.HttpRequestError:""));
        }
        return string.Join(" -> ",parts);
    }
    async Task PersistSchedule()
    {
        byte[] bytes=JsonSerializer.SerializeToUtf8Bytes(new Schedule(retryAfter,failures,cursor));
        string temp=SchedulePath+".partial";
        CrashPoint("schedule_before_write");
        if(File.Exists(temp))File.Delete(temp);
        await budget.WriteAsync(temp,bytes,false,essential:true);
        CrashPoint("schedule_partial_written");
        File.Move(temp,SchedulePath,true);
        CrashPoint("schedule_moved");
    }
    public Task StartAsync()
    {
        worker ??= Task.Run(Loop);
        return Task.CompletedTask;
    }
    // The queued v2 bytes as an S2HR/3 container, proven before it is used: streaming decode into an incremental
    // SHA-256 + length check matches the file's length and SHA-256 without allocating a second full v2 buffer.
    byte[]? TryEncodeVerifiedV3(ref byte[] exactV2, bool releaseSourceAfterEncode, CancellationToken ct)
    {
        try
        {
            byte[] v2Sha = SHA256.HashData(exactV2);
            ulong v2Length = (ulong)exactV2.Length;
            ct.ThrowIfCancellationRequested();
            byte[] v3Bytes = EncodeOverrideForTest is { } custom
                ? custom(exactV2)
                : S2hrCodec.EncodeJson(exactV2, S2hrCodec.DefaultK, ct);
            if (releaseSourceAfterEncode) exactV2 = [];
            if (v3Bytes.Length is < 1 or > MaxBodyBytes)
                return null;
            ct.ThrowIfCancellationRequested();
            S2hrCodec.VerifyDecodeToV2(v3Bytes, out var parsed, out ulong decodedBytes, out byte[] decodedSha, ct: ct);
            if (parsed.V2Bytes != v2Length ||
                decodedBytes != v2Length ||
                !parsed.V2Sha256.AsSpan().SequenceEqual(v2Sha) ||
                !decodedSha.AsSpan().SequenceEqual(v2Sha))
                return null;
            return v3Bytes;
        }
        catch (Exception e) when (e is not OperationCanceledException)
        {
            return null;
        }
    }
    public Task EnqueueAsync(RunPayload payload, CancellationToken ct = default) => EnqueueDurableAsync(payload, null, ct);
    internal string RetainedPayloadPath(string runId) =>
        Path.Combine(budget.Root, "incomplete", runId + ".jsonl." + Path.GetFileName(directory) + ".payload");
    internal async Task<string?> StageHandoffAsync(RunPayload payload)
    {
        string saved = RetainedPayloadPath(payload.run_id);
        byte[] bytes = JsonSerializer.SerializeToUtf8Bytes(payload, RecordingFormat.Json);
        string temp = saved + ".partial";
        await budget.WriteAsync(temp, bytes, false, essential: true);
        File.Move(temp, saved);
        return saved;
    }
    internal async Task EnqueueDurableAsync(RunPayload payload, string? durable, CancellationToken ct = default)
    {
        if (payload.ai_teammate_seats is { Length: > 0 })
            throw new InvalidOperationException("AI teammate runs cannot upload as human runs");
        if(payload.input_seed?.StartsWith("old",StringComparison.Ordinal)==true)throw new ArgumentException("legacy seed excluded");
        payload=payload with{seed=UploadMetadata.Seed(payload.seed),input_seed=payload.input_seed is null?null:UploadMetadata.Seed(payload.seed)};
        UploadMetadata.Validate(UploadMetadata.Mods(payload),payload.patch_audit);
        byte[] bytes = JsonSerializer.SerializeToUtf8Bytes(payload, RecordingFormat.Json);
        if (!Guid.TryParseExact(payload.run_id, "D", out var id) ||
            id.ToString() != payload.run_id || payload.run_id[14] != '4')
            throw new ArgumentException("run_id");
        await gate.WaitAsync(ct).ConfigureAwait(false);
        try
        {
            // A run that began before "delete all" is not queued at all (a capture that was still running then).
            // Checked under the lock "delete all" takes to set the barrier, so a write cannot slip in behind it.
            if(StartedUnix(payload)<=Barrier())
            {
                if(durable is not null&&File.Exists(durable))File.Delete(durable);
                if (!File.Exists(OversizeBodyPath(payload.run_id)) && !File.Exists(JsonBodyPath(payload.run_id)))
                    budget.DeleteAcknowledgedJournal(payload.run_id);
                return;
            }
            Directory.CreateDirectory(directory);
            string jsonBody = JsonBodyPath(payload.run_id);
            string oversizeBody = OversizeBodyPath(payload.run_id);
            string path = bytes.Length > MaxBodyBytes ? oversizeBody : jsonBody;
            string otherPath = bytes.Length > MaxBodyBytes ? jsonBody : oversizeBody;
            if (File.Exists(otherPath))
                throw new InvalidOperationException("local idempotency conflict");
            if (File.Exists(path))
            {
                if (!(await File.ReadAllBytesAsync(path, ct)).AsSpan().SequenceEqual(bytes))
                    throw new InvalidOperationException("local idempotency conflict");
                if (durable is not null) File.Delete(durable);
                return;
            }
            var pending = Directory.GetFiles(directory, "*.json*");
            if (pending.Length >= 100 || pending.Sum(p => new FileInfo(p).Length) + bytes.Length > 256L * 1024 * 1024)
            {
                CapacityWarning?.Invoke();
                throw new InvalidOperationException("queue_full");
            }
            if (durable is null) await SaveNew(path, bytes, ct);
            else
            {
                string expected = RetainedPayloadPath(payload.run_id);
                if (Path.GetFullPath(durable) != Path.GetFullPath(expected) ||
                    !(await File.ReadAllBytesAsync(durable, ct)).AsSpan().SequenceEqual(bytes))
                    throw new InvalidOperationException("durable handoff mismatch");
                CrashPoint("before_handoff_move");
                // Same filesystem: promote existing durable bytes, no second allocation/quota.
                File.Move(durable, path);
                CrashPoint("after_handoff_move");
            }
        }
        finally { gate.Release(); }
    }
    async Task SaveNew(string path, byte[] bytes, CancellationToken ct)
    {
        string temp = path + "." + Guid.NewGuid().ToString("N") + ".partial";
        await budget.WriteAsync(temp, bytes, append: false, ct);
        File.Move(temp, path);
    }
    async Task<byte[]> BoundedBody(HttpResponseMessage response, CancellationToken ct)
    {
        await using var input = await response.Content.ReadAsStreamAsync(ct);
        using var output = new MemoryStream();
        byte[] buffer = new byte[4097];
        int n;
        while ((n = await input.ReadAsync(buffer.AsMemory(0, Math.Min(buffer.Length, 4097 - (int)output.Length)), ct)) > 0)
        {
            await output.WriteAsync(buffer.AsMemory(0, n), ct);
            if (output.Length > 4096) throw new JsonException("acknowledgement limit");
        }
        return output.ToArray();
    }
    void Retry(HttpResponseMessage response)
    {
        if ((int)response.StatusCode is not (429 or 503)) return;
        var delay = response.Headers.RetryAfter?.Delta ??
            (response.Headers.RetryAfter?.Date - now());
        if (delay is { } value && value > TimeSpan.Zero)
            serverRetryAfter = now().Add(value > TimeSpan.FromDays(1) ? TimeSpan.FromDays(1) : value);
    }
    public async Task<bool> AttemptAsync(string runId, CancellationToken ct = default)
    {
        using var deadline = CancellationTokenSource.CreateLinkedTokenSource(ct);
        deadline.CancelAfter(TimeSpan.FromSeconds(120));
        ct = deadline.Token;
        if (!Guid.TryParseExact(runId, "D", out var id) || id.ToString() != runId) throw new ArgumentException("run_id");
        await gate.WaitAsync(ct);
        bool attempted=false,success=false,stale=false,waiting=false;
        string? reserved=null; // a receipt slot this attempt created and has not filled
        try
        {
            dirSync.Inflight = deadline;
            // Full fence: either BeginChoicesChange sees this token and cancels it, or this check sees the change.
            Interlocked.MemoryBarrier();
            if (ChoicesChanging) throw new ChoicesChanged();
            CrashPoint("attempt_acquired_gate");
            string jsonPath = JsonBodyPath(runId);
            string oversizePath = OversizeBodyPath(runId);
            if (HasBodyCollision(runId)) return false;
            if (File.Exists(jsonPath) && new FileInfo(jsonPath).Length > MaxBodyBytes)
            {
                CrashPoint("before_promotion");
                File.Move(jsonPath, oversizePath);
                CrashPoint("after_promotion");
            }
            if (Allowed?.Invoke() == false)
            {
                if (File.Exists(oversizePath)) return false;
                PurgeOrdinary(runId);
                success = true;
                return true;
            }
            bool isOversize;
            string bodyPath;
            if (File.Exists(jsonPath))
            {
                bodyPath = jsonPath;
                isOversize = false;
            }
            else if (File.Exists(oversizePath))
            {
                if (OversizeRefusedRecently(runId)) return false;
                // Past the hold or disallowed by current choices: no declaration, no body, no request.
                if (!OversizeEligibleForScan(runId)) return false;
                bodyPath = oversizePath;
                isOversize = true;
            }
            else return false;

            // Before the schedule: a back-off or Retry-After never keeps a <=16 MiB run past its hold.
            // Oversize files have no client-side age rule.
            if(!isOversize && ExpireHeld(runId)){success=true;return true;}
            if(!scheduleLoaded)
            {
                if(File.Exists(SchedulePath))
                {
                    if(new FileInfo(SchedulePath).Length>1024)return false;
                    var saved=JsonSerializer.Deserialize<Schedule>(await File.ReadAllBytesAsync(SchedulePath,ct))!;
                    retryAfter=saved.next;failures=Math.Clamp(saved.failures,0,10);cursor=saved.cursor;
                }
                scheduleLoaded=true;
            }
            if (now() < retryAfter) return false;
            // Renew an existing oversize refusal marker before the attempt starts so every retry — whether it
            // ends in 503, timeout, lost connection, refusal, or a crash — is spaced at least 24 hours.
            if (isOversize && budget.IsServerRejected(runId))
            {
                CrashPoint("before_touch_refusal_marker");
                RefuseOversize(runId);
                CrashPoint("after_touch_refusal_marker");
            }
            attempted=true;
            cursor=runId; // Persist fair rotation even when this candidate is ambiguous.
            // Persist a crash-safe lease before any network attempt.
            retryAfter=now().AddMinutes(3);
            await PersistSchedule();
            CrashPoint("after_persist_schedule");

            byte[] rawDiskBytes = await File.ReadAllBytesAsync(bodyPath, ct);
            if (!isOversize && rawDiskBytes.Length > MaxBodyBytes)
            {
                if (File.Exists(oversizePath)) return false;
                File.Move(jsonPath, oversizePath);
                bodyPath = oversizePath;
                isOversize = true;
                if (OversizeRefusedRecently(runId) || !OversizeEligibleForScan(runId)) return false;
                if (budget.IsServerRejected(runId)) RefuseOversize(runId);
            }
            CrashPoint("after_read_body");

            string receiptPath = jsonPath + ".receipt";

            static UploadReceipt BuildReceipt(RunPayload p, string receiptSchema, byte[] wireGzip, out string wireSha)
            {
                wireSha = Convert.ToHexStringLower(SHA256.HashData(wireGzip));
                var built = new UploadReceipt(receiptSchema, p.action_schema,
                    ServerRecordingPrefix + wireSha + ".gz", wireSha, wireGzip.Length,
                    p.game_version, p.game_dll_sha256, p.character, p.ascension, p.party_size,
                    UploadMetadata.Mods(p), p.training?.vanilla_fingerprint, p.training?.decision,
                    RecordingFormat.AuditSummary(p.patch_audit))
                    { started = StartedUnix(p) };
                if (p.party_size > 1) built = built with { run = p.shared_run_id, seat = p.local_seat };
                return built;
            }
            static async Task<byte[]> CompressAsync(byte[] plain, CancellationToken token)
            {
                using var compressed = new MemoryStream();
                using (var gzip = new GZipStream(compressed, CompressionLevel.SmallestSize, true))
                    await gzip.WriteAsync(plain, token);
                return compressed.ToArray();
            }

            async Task<int> PostReceiptAsync(UploadReceipt toSend)
            {
                CrashPoint("before_post_receipt");
                using var receiptRequest = new HttpRequestMessage(HttpMethod.Post, Endpoint);
                UploadMetadata.Receipt(toSend);
                byte[] receiptBytes = JsonSerializer.SerializeToUtf8Bytes(toSend);
                receiptRequest.Content = new ByteArrayContent(receiptBytes);
                receiptRequest.Content.Headers.ContentType = new MediaTypeHeaderValue("application/json") { CharSet = "utf-8" };
                using var acknowledgement = await SendAsync(receiptRequest, ct);
                CrashPoint("after_post_receipt_http");
                Retry(acknowledgement);
                int statusCode = (int)acknowledgement.StatusCode;
                if (statusCode == 409) return 409;
                if (statusCode == 422 && toSend.catbox_url == ServerRecordingPrefix + toSend.sha256 + ".gz" &&
                    await ReceiptError(acknowledgement, ct) == "recording_missing")
                {
                    if (File.Exists(receiptPath))
                    {
                        CrashPoint("before_drop_stale_receipt");
                        File.Delete(receiptPath);
                    }
                    return 4220; // recording_missing: receipt dropped for retry
                }
                if (statusCode is 400 or 413 or 422) return statusCode;
                if (statusCode is not (200 or 201)) return statusCode;
                using var ack = JsonDocument.Parse(await BoundedBody(acknowledgement, ct));
                var root = ack.RootElement;
                if (root.ValueKind != JsonValueKind.Object || root.EnumerateObject().Count() != 3 ||
                    !root.TryGetProperty("receipt_sha256", out var receiptAck) ||
                    receiptAck.GetString() != Convert.ToHexStringLower(SHA256.HashData(receiptBytes)) ||
                    !root.TryGetProperty("sha256", out var hash) || hash.GetString() != toSend.sha256 ||
                    !root.TryGetProperty("status", out var status) ||
                    status.GetString() != (statusCode == 201 ? "accepted" : "duplicate"))
                    return 500;
                // Acknowledged: exactly the uploaded body and its receipt are removed.
                deadlines.Remove(runId);
                CrashPoint("ack_before_delete");
                budget.DeleteAcknowledgedJournal(runId);
                CrashPoint("ack_journal_deleted");
                File.Delete(bodyPath);
                CrashPoint("ack_body_deleted");
                File.Delete(receiptPath);
                CrashPoint("ack_receipt_deleted");
                success = true;
                try { Accepted?.Invoke(toSend); }
                catch (Exception e) { Console.Error.WriteLine("[HumanPlayRecorder] accepted callback failed: " + e.GetType().Name); }
                return 201;
            }

            void RejectV2()
            {
                // Terminal: the retained journal stays for the player but is no storage problem (no warning).
                CrashPoint("reject_before_mark");
                budget.MarkServerRejected(runId);
                CrashPoint("reject_marked");
                File.Move(bodyPath, bodyPath + ".rejected");
                CrashPoint("reject_body_moved");
                File.Move(receiptPath, receiptPath + ".rejected");
                CrashPoint("reject_receipt_moved");
                File.SetLastWriteTimeUtc(bodyPath + ".rejected", DateTime.UtcNow);
                File.SetLastWriteTimeUtc(receiptPath + ".rejected", DateTime.UtcNow);
            }

            // The server refused a recording of an unverified build: an expected answer until the server verifies
            // that build, so it is settled like a handled item (no failure that slows the queue) and not reported
            // per run.
            void UnverifiedRefused()
            {
                success = true;
                if (Interlocked.Exchange(ref unverifiedRefusalLogged, 1) == 0)
                    Console.Error.WriteLine("[HumanPlayRecorder] the server does not accept recordings from unverified " +
                        "game builds yet; they stay on this PC and are not sent again");
            }

            // A saved receipt belongs to the published v2 path and is handled as the published build handles it.
            // The v3 path never writes one: its receipt lives in memory for one attempt.
            if (File.Exists(receiptPath) || Directory.Exists(receiptPath))
            {
                if (isOversize || Directory.Exists(receiptPath) || new FileInfo(receiptPath).Length > 16384) return false;
                var savedReceipt = JsonSerializer.Deserialize<UploadReceipt>(await File.ReadAllBytesAsync(receiptPath, ct))!;
                if (savedReceipt is null || !RecordingURL(savedReceipt.catbox_url,savedReceipt.sha256) ||
                    savedReceipt.sha256 is not { Length: 64 } || savedReceipt.sha256.Any(c => c is not (>= '0' and <= '9' or >= 'a' and <= 'f')) ||
                    savedReceipt.bytes is < 1 or > MaxBodyBytes + 65536) return false;
                // No released build saves a receipt of another schema, and none is ever sent from disk.
                if (savedReceipt.schema is not ("sts2-human-run-v1" or "sts2-human-run-v2")) return false;
                // The receipt says whether its run is from an unverified build, before any network contact: one the
                // server already refused is not offered again, as on the fresh path.
                bool savedUnverified = savedReceipt.decision == "unverified";
                if (savedUnverified && budget.IsServerRejected(runId)) { waiting = true; return false; }
                if(savedReceipt.started is {} began&&began<=Barrier()){PurgeOrdinary(runId);success=true;return true;}
                // A saved receipt waits for the server like a new run does: the same limit, before any network contact.
                var savedPayload = JsonSerializer.Deserialize<RunPayload>(rawDiskBytes,RecordingFormat.Json)!;
                var savedHoldEnd = HoldEnd(savedPayload,bodyPath);
                if(now()>=savedHoldEnd)
                {
                    if(savedUnverified||KeptLocally(runId,savedPayload)){waiting=true;return false;}
                    PurgeOrdinary(runId);success=true;return true;
                }
                // A receipt saved earlier carries the choices of its time, not necessarily today's.
                savedReceipt = await Recheck(savedReceipt, runId, receiptPath, true, false, savedHoldEnd, ct);
                int savedCode = await PostReceiptAsync(savedReceipt);
                if (savedCode is 400 or 413 or 422) { RejectV2(); if (savedUnverified) UnverifiedRefused(); }
                return savedCode == 201;
            }

            // One typed parse. A document with members the recorder does not write is still read (the v2 path
            // sends it as the published build would), but is never encoded as v3.
            // Parsing here and encoding below are CPU work on a thread-pool thread, never the caller's. The attempt
            // stops waiting for it the moment it is cancelled (Delete All, a settings change, shutdown), so the
            // directory lock is released at once; the abandoned work touches no file and ends at its next check.
            // Only the head of the document is kept (everything a receipt and the rules below need): the rows are
            // released before the encoder runs, so the two never add up in memory.
            var (strict, payload) = await Task.Run(
                () => S2hrCodec.ParseUploadHead(rawDiskBytes, ct),
                CancellationToken.None).WaitAsync(ct);
            if (payload.ai_teammate_seats is { Length: > 0 }) return false;
            if(payload.input_seed?.StartsWith("old",StringComparison.Ordinal)==true)return false;
            string canonicalSeed = UploadMetadata.Seed(payload.seed);
            string? canonicalInputSeed = payload.input_seed is null ? null : UploadMetadata.Seed(payload.seed);
            // Only the exact bytes on disk are ever encoded as v3.
            bool exactDisk = strict && payload.seed == canonicalSeed && payload.input_seed == canonicalInputSeed;
            payload = payload with { seed = canonicalSeed, input_seed = canonicalInputSeed };
            if(!UploadMetadata.Admissible(payload.training?.decision,payload.training?.vanilla_fingerprint,payload.game_dll_sha256))
                return false; // Pre-gate captures are not silently promoted.
            // A recording of an unverified build the server has refused is not offered again: it stays on this PC
            // (its journal and, over 16 MiB, its .json.oversize) and sends nothing.
            bool unverified = payload.training?.decision == "unverified";
            if (unverified && budget.IsServerRejected(runId)) { waiting = true; return false; }
            UploadMetadata.Validate(UploadMetadata.Mods(payload),payload.patch_audit);
            // A run that began before "delete all" never leaves the PC; .json.oversize is never auto-deleted.
            if(StartedUnix(payload)<=Barrier())
            {
                if(isOversize){waiting=true;return false;}
                PurgeOrdinary(runId);success=true;return true;
            }
            // A multiplayer run is held locally for a limited time only (ExpireHeld above states the rule).
            // The same deadline is checked again right before every network step (Recheck).
            var holdEnd = HoldEnd(payload, bodyPath);
            if(now()>=holdEnd)
            {
                // An oversize file, or a run kept locally (KeptLocally), is never deleted by age; past its hold it is
                // only no longer uploaded.
                if(isOversize||unverified||budget.IsServerRejected(runId)){waiting=true;return false;}
                PurgeOrdinary(runId);success=true;return true;
            }

            // The player's choices, before any network contact.
            var probeReceipt = BuildReceipt(payload, payload.schema, [0], out _) with { bytes = 1 };
            if(StampReceipt is {} stamp)
            {
                // No durable owner key yet: hold the recording rather than upload what could never be deleted.
                if(stamp(probeReceipt) is not {} stamped)return false;
                probeReceipt=stamped;
            }
            if(probeReceipt is {training:false,replay:false})
            {
                // Consent withdrawn after the run: nothing leaves the PC; .json.oversize stays for the player.
                if(isOversize){waiting=true;return false;}
                PurgeOrdinary(runId);
                success=true;
                return true;
            }
            UploadMetadata.Receipt(probeReceipt);
            probeReceipt = await Recheck(probeReceipt, runId, receiptPath, false, isOversize, holdEnd, ct);

            // No byte of a multiplayer run leaves the PC until the server confirms that every seat of the run
            // has declared its consent (this install's declaration included).
            if(probeReceipt.party_size>1)
            {
                switch(await ClearanceAsync(probeReceipt,ct))
                {
                    case RunClearance.Cleared: break;
                    case RunClearance.Refused:
                        if (isOversize) RefuseOversize(runId);
                        else PurgeOrdinary(runId);
                        success=true;return true;
                    case RunClearance.Pending:
                        // Kept locally while the other seats may still declare.
                        waiting=true;return false;
                    default: return false;
                }
            }

            // Format. v3 only to a server that advertises it, and only a container proven against the file.
            probeReceipt = await Recheck(probeReceipt, runId, receiptPath, false, isOversize, holdEnd, ct);
            bool? advertised = await ServerSupportsV3Async(ct);
            if (advertised is null) return false;
            if (advertised != true && isOversize) { waiting = true; return false; }
            byte[]? wire = null;
            if (advertised == true && exactDisk)
            {
                CrashPoint("v3_encode_started");
                var compressionLevel = V3CompressionLevelForTest ?? CompressionLevel.SmallestSize;
                byte[] diskBytes = rawDiskBytes;
                if (isOversize) rawDiskBytes = [];
                wire = await Task.Run(() =>
                {
                    try
                    {
                        byte[]? container = TryEncodeVerifiedV3(ref diskBytes, isOversize, ct);
                        return container is null || ct.IsCancellationRequested ? null : StableGzip.Compress(container, compressionLevel);
                    }
                    catch (OperationCanceledException) { return null; }
                }, CancellationToken.None).WaitAsync(ct);
                ct.ThrowIfCancellationRequested();
            }
            // Over 16 MiB there is no v2 form to send: the file stays .json.oversize, untouched.
            if (wire is null && isOversize) return false;
            CrashPoint("after_encode_decision");

            if (wire is not null)
            {
                // Nothing of a v3 attempt is written to disk. The body goes only to the server's content-addressed
                // copy; a retry after a lost acknowledgement is deduplicated on the server by logical v2 identity
                // even if a later runtime or fallback sends different gzip or v2 bytes.
                var v3Receipt = BuildReceipt(payload, S2hrCodec.ContainerSchema, wire, out string wireSha) with
                {
                    owner = probeReceipt.owner,
                    public_replay = probeReceipt.public_replay,
                    training = probeReceipt.training,
                    replay = probeReceipt.replay
                };
                UploadMetadata.Receipt(v3Receipt);
                v3Receipt = await Recheck(v3Receipt, runId, receiptPath, false, isOversize, holdEnd, ct);
                var (v3Url, v3Code) = await ServerCopyWithStatusAsync(wire, wireSha, ct);
                CrashPoint("after_v3_body");
                if (v3Url is not null)
                {
                    v3Receipt = await Recheck(v3Receipt, runId, receiptPath, false, isOversize, holdEnd, ct);
                    v3Code = await PostReceiptAsync(v3Receipt);
                    if (v3Code == 201) return true;
                }
                if (v3Code is not (400 or 413 or 422)) return false;
                // The server refused the v3 form of this recording. What it advertises is not changed by that.
                // Over 16 MiB: the published marker (no storage warning, the file stays listed), and another try in 24 hours.
                if (isOversize)
                {
                    CrashPoint("before_oversize_refusal_mark");
                    RefuseOversize(runId);
                    CrashPoint("after_oversize_refusal_mark");
                    if (unverified) UnverifiedRefused();
                    return false;
                }
                // At most 16 MiB: the same attempt goes on as v2.
            }

            // The published v2 path, byte for byte: the document as RecordingFormat.Json writes it, the receipt
            // slot reserved before the upload and filled after it.
            byte[] v2Bytes = await Task.Run(() => JsonSerializer.SerializeToUtf8Bytes(
                JsonSerializer.Deserialize<RunPayload>(rawDiskBytes, RecordingFormat.Json)! with { seed = canonicalSeed, input_seed = canonicalInputSeed },
                RecordingFormat.Json), CancellationToken.None).WaitAsync(ct);
            if (v2Bytes.Length > MaxBodyBytes) return false;
            byte[] gzBytes = await CompressAsync(v2Bytes, ct);
            var receipt = BuildReceipt(payload, payload.schema, gzBytes, out string sha) with
            {
                owner = probeReceipt.owner,
                public_replay = probeReceipt.public_replay,
                training = probeReceipt.training,
                replay = probeReceipt.replay
            };
            UploadMetadata.Receipt(receipt);
            // The largest possible URL must fit before creating any remote file.
            receipt = await Recheck(receipt, runId, receiptPath, false, false, holdEnd, ct);
            CrashPoint("before_reserve_receipt");
            await budget.ReserveReceiptAsync(receiptPath, ct);
            reserved = receiptPath;
            CrashPoint("after_reserve_receipt");
            // A multiplayer recording goes only to the server's copy: the server reads its party size there, and
            // Catbox files cannot be deleted.
            string? url = receipt.party_size > 1 ? null : await CatboxAsync(gzBytes, ct);
            // The server copy is content-addressed, so a failed or ambiguous attempt is safe to repeat.
            receipt = await Recheck(receipt, runId, receiptPath, false, false, holdEnd, ct);
            int copyCode = 0;
            try { if (url is null) (url, copyCode) = await ServerCopyWithStatusAsync(gzBytes, sha, ct); }
            catch { File.Delete(receiptPath); reserved = null; throw; }
            if (url is null)
            {
                CrashPoint("before_release_reservation");
                File.Delete(receiptPath);
                reserved = null;
                // An unverified build's recording the server will not store: kept on this PC, not retried.
                if (unverified && copyCode is 400 or 413 or 422)
                {
                    budget.MarkServerRejected(runId);
                    File.Move(bodyPath, bodyPath + ".rejected");
                    File.SetLastWriteTimeUtc(bodyPath + ".rejected", DateTime.UtcNow);
                    UnverifiedRefused();
                }
                return false;
            }
            CrashPoint("after_body_upload");
            receipt = receipt with { catbox_url = url };
            receipt = await Recheck(receipt, runId, receiptPath, false, false, holdEnd, ct);
            CrashPoint("before_fill_receipt");
            await budget.FillReceiptAsync(receiptPath, JsonSerializer.SerializeToUtf8Bytes(receipt), ct);
            reserved = null;
            CrashPoint("after_fill_receipt");
            receipt = await Recheck(receipt, runId, receiptPath, true, false, holdEnd, ct);
            int code = await PostReceiptAsync(receipt);
            if (code is 400 or 413 or 422) { RejectV2(); if (unverified) UnverifiedRefused(); }
            return code == 201;
        }
        // The player changed what may be shared mid-attempt, or the party hold ended during it: nothing of this
        // attempt is kept, and it is not a failure that earns a back-off.
        catch (Exception error) when (error is ChoicesChanged or HoldEnded || error is OperationCanceledException &&
            (ChoicesChanging || dirSync.CancelledForChoices == deadline))
        {
            stale=true;
            if(reserved is not null&&File.Exists(reserved))File.Delete(reserved);
            return false;
        }
        // Corrupt bodies, missing/locked files and network failures are item
        // failures, never worker-task failures or gameplay exceptions.
        catch (Exception error)
        {
            LastDiagnostic="[HumanPlayRecorder] upload failed: "+TransportDiagnostic(error);
            Console.Error.WriteLine(LastDiagnostic);
            return false;
        }
        finally {
            dirSync.Inflight = null;
            if(attempted&&!stale) {
                failures=success||waiting?0:Math.Min(failures+1,10);
                var delay=TimeSpan.FromSeconds(success?60:waiting?PendingPoll.TotalSeconds*(0.8+0.4*jitter()):
                    Math.Min(21600,60*Math.Pow(2,failures-1))*(0.8+0.4*jitter()));
                retryAfter=now().Add(delay);
                if(!success&&serverRetryAfter>retryAfter)retryAfter=serverRetryAfter;
                try {await PersistSchedule();}catch(Exception){retryAfter=now().AddHours(6);}
            }
            gate.Release();
        }
    }
    // Null when Catbox refuses (412/503 since 2026-11-02), answers with no link, or cannot be reached.
    // Its own deadline leaves the 120 s attempt enough time for the server copy.
    async Task<string?> CatboxAsync(byte[] bytes, CancellationToken attempt)
    {
        using var limit = CancellationTokenSource.CreateLinkedTokenSource(attempt);
        limit.CancelAfter(TimeSpan.FromSeconds(45));
        var ct = limit.Token;
        try
        {
            CrashPoint("before_catbox");
            using var form = new MultipartFormDataContent();
            form.Add(new StringContent("fileupload"), "reqtype");
            var file = new ByteArrayContent(bytes);
            file.Headers.ContentType = new MediaTypeHeaderValue("application/gzip");
            form.Add(file, "fileToUpload", "recording.json.gz");
            using var request = new HttpRequestMessage(HttpMethod.Post, CatboxEndpoint) { Content = form };
            using var response = await SendAsync(request, ct);
            CrashPoint("after_catbox_http");
            if (response.StatusCode != HttpStatusCode.OK) return null;
            string url = new UTF8Encoding(false, true).GetString(await BoundedBody(response, ct)).Trim();
            return CatboxURL.IsMatch(url) ? url : null;
        }
        catch (Exception error) when (!attempt.IsCancellationRequested)
        {
            LastDiagnostic="[HumanPlayRecorder] catbox upload failed, using server copy: "+TransportDiagnostic(error);
            Console.Error.WriteLine(LastDiagnostic);
            return null;
        }
    }
    async Task<string?> ReceiptError(HttpResponseMessage response, CancellationToken ct)
    {
        try
        {
            using var reply = JsonDocument.Parse(await BoundedBody(response, ct));
            return reply.RootElement.ValueKind == JsonValueKind.Object &&
                reply.RootElement.TryGetProperty("error", out var e) && e.ValueKind == JsonValueKind.String ? e.GetString() : null;
        }
        catch (JsonException) { return null; }
    }
    async Task<(string? Url, int StatusCode)> ServerCopyWithStatusAsync(byte[] bytes, string sha, CancellationToken ct)
    {
        CrashPoint("before_server_copy");
        using var request = new HttpRequestMessage(HttpMethod.Post, RecordingEndpoint) { Content = new ByteArrayContent(bytes) };
        request.Content.Headers.ContentType = new MediaTypeHeaderValue("application/gzip");
        using var response = await SendAsync(request, ct);
        CrashPoint("after_server_copy_http");
        Retry(response);
        int status = (int)response.StatusCode;
        if (status is not (200 or 201)) return (null, status);
        using var reply = JsonDocument.Parse(await BoundedBody(response, ct));
        string url = ServerRecordingPrefix + sha + ".gz";
        bool match = reply.RootElement.ValueKind == JsonValueKind.Object &&
            reply.RootElement.TryGetProperty("url", out var u) && u.ValueKind == JsonValueKind.String && u.GetString() == url;
        return (match ? url : null, status);
    }
    internal async Task<bool> ScanOnceAsync(CancellationToken ct = default)
    {
        try
        {
            Directory.CreateDirectory(directory);
            await RetryRetainedAsync(ct);
            await ExpireHeldAsync(ct);
            if(!scheduleLoaded&&File.Exists(SchedulePath))
            {
                if(new FileInfo(SchedulePath).Length>1024)return false;
                var saved=JsonSerializer.Deserialize<Schedule>(await File.ReadAllBytesAsync(SchedulePath,ct))!;
                retryAfter=saved.next;failures=Math.Clamp(saved.failures,0,10);cursor=saved.cursor;
                scheduleLoaded=true;
            }
            bool complete = true;
            bool skipOversizeForWindow = serverCapability is { Supported: false, CheckedAt: var checkedAt } &&
                now() - checkedAt < PendingPoll;
            var candidateIds = await Task.Run(() => Directory.GetFiles(directory, "*.json*")
                .Select(Path.GetFileName)
                .Where(n => n is not null &&
                    (n.EndsWith(".json", StringComparison.Ordinal) ||
                     (!skipOversizeForWindow && n.EndsWith(".json.oversize", StringComparison.Ordinal))))
                .Select(n => QueuedFile.Match(n!))
                .Where(m => m.Success)
                .Select(m => m.Groups[1].Value)
                .Distinct(StringComparer.Ordinal)
                .Where(id => !HasBodyCollision(id))
                .Where(id => File.Exists(JsonBodyPath(id)) || !OversizeRefusedRecently(id) && OversizeEligibleForScan(id))
                .OrderBy(id => cursor is not null && StringComparer.Ordinal.Compare(id, cursor) <= 0 ? 1 : 0)
                .ThenBy(id => id, StringComparer.Ordinal)
                .ToArray(), ct).ConfigureAwait(false);
            foreach (var runId in candidateIds)
            {
                if (now() < retryAfter || ct.IsCancellationRequested) break;
                try
                {
                    complete &= await AttemptAsync(runId, ct);
                    break; // One item per interval; failures cannot fan out across backlog.
                }
                catch (Exception) { complete = false; }
            }
            return complete;
        }
        catch (Exception) { return false; }
    }
    internal async Task RetryRetainedAsync(CancellationToken ct = default)
    {
        string incomplete = Path.Combine(budget.Root, "incomplete");
        if (!Directory.Exists(incomplete)) return;
        string suffix = "." + Path.GetFileName(directory) + ".payload";
        foreach (string durable in Directory.GetFiles(incomplete, "*.jsonl" + suffix).Order(StringComparer.Ordinal))
        {
            string journal = durable[..^suffix.Length];
            try { budget.OpenJournal(journal); }
            catch (IOException) { continue; } // Active handoff or another retry owns it.
            try
            {
                CrashPoint("before_read_retained");
                var payload = JsonSerializer.Deserialize<RunPayload>(await File.ReadAllBytesAsync(durable, ct), RecordingFormat.Json)
                    ?? throw new JsonException("retained payload missing");
                await EnqueueDurableAsync(payload, durable, ct);
            }
            catch (Exception e) when (e is IOException or InvalidOperationException or JsonException or UnauthorizedAccessException)
            {
                // A full queue has already raised the capacity warning (EnqueueDurableAsync); nothing else is about space.
                Console.Error.WriteLine("[HumanPlayRecorder] retained handoff retry failed: " + e.GetType().Name);
            }
            finally { budget.CloseJournal(journal); }
        }
        // A retained journal without a payload in any queue is never fabricated into one or discarded:
        // the player removes it in the local storage window.
        if (budget.HasUnqueuedRetainedJournal()) CapacityWarning?.Invoke();
    }
    // Launch: every staged handoff is retried into its own queue; the warning is raised only when a queue had
    // no room or a retained journal has no payload left in any queue.
    internal static async Task RecoverRetainedAsync(LocalStorageBudget storage, Action warning, Action<string>? crashPointForTest = null)
    {
        foreach (var name in new[] { "pending", "uncertified" })
        {
            await using var recovery = new UploadQueue(Path.Combine(storage.Root, name), budget: storage)
                { CapacityWarning = warning, CrashPointForTest = crashPointForTest };
            await recovery.RetryRetainedAsync();
        }
    }
    // The local storage window: removes runs from this PC only. The attempt in progress is stopped first, so a
    // run is never deleted under its own upload; the server and the "delete all" cutoff are untouched.
    // Returns how many runs were left because their journal is still owned (recording or handoff).
    public async Task<int> DeleteLocalAsync(IReadOnlyCollection<string> runIds)
    {
        Interlocked.Increment(ref dirSync.CancelPending);
        try{dirSync.Inflight?.Cancel();}catch(ObjectDisposedException){}
        try
        {
            await gate.WaitAsync().ConfigureAwait(false);
            try
            {
                int left=0;
                foreach(string id in runIds)if(!await budget.DeleteRunAsync(id))left++;
                return left;
            }
            finally{gate.Release();}
        }
        finally{Interlocked.Decrement(ref dirSync.CancelPending);}
    }
    async Task Loop()
    {
        while (!stop.IsCancellationRequested)
        {
            try { await ScanOnceAsync(stop.Token); }
            catch (Exception) { /* Keep the lifetime task alive even on a scan failure. */ }
            var wait = TimeSpan.FromSeconds(60);
            if (retryAfter - now() > wait) wait = retryAfter - now();
            // Expiry has its own clock: wake at least this often to end held runs, whatever the back-off says.
            if (wait > PendingPoll) wait = PendingPoll;
            try { await Task.Delay(wait, stop.Token); }
            catch (OperationCanceledException) when (stop.IsCancellationRequested) { break; }
        }
    }
    public async ValueTask DisposeAsync()
    {
        stop.Cancel();
        if (worker is not null) await worker.ConfigureAwait(false);
        client.Dispose(); stop.Dispose();
    }
}
