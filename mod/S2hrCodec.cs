#if !OFFLINE
using System.Buffers.Binary;
using System.Globalization;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace HumanPlayRecorder;

public enum S2hrKind : byte { Null, Bool, Num, Str, Arr, Obj }

public sealed class S2hrValue
{
    public static readonly S2hrValue Null = new(S2hrKind.Null, false, null, null, null);
    public static readonly S2hrValue False = new(S2hrKind.Bool, false, null, null, null);
    public static readonly S2hrValue True = new(S2hrKind.Bool, true, null, null, null);

    public S2hrKind Kind { get; }
    public bool BoolVal { get; }
    public string? Text { get; }
    public S2hrValue[]? ArrItems { get; }
    public (string Name, S2hrValue Val)[]? ObjMembers { get; }

    S2hrValue(S2hrKind kind, bool boolVal, string? text, S2hrValue[]? arr, (string, S2hrValue)[]? obj)
    {
        Kind = kind;
        BoolVal = boolVal;
        Text = text;
        ArrItems = arr;
        ObjMembers = obj;
    }

    public static S2hrValue FromBool(bool v) => v ? True : False;
    public static S2hrValue FromNum(string lexeme) => new(S2hrKind.Num, false, lexeme, null, null);
    public static S2hrValue FromStr(string value) => new(S2hrKind.Str, false, value, null, null);
    public static S2hrValue FromArr(S2hrValue[] items) => new(S2hrKind.Arr, false, null, items, null);
    public static S2hrValue FromObj((string Name, S2hrValue Val)[] members) => new(S2hrKind.Obj, false, null, null, members);

    public bool IsObj => Kind == S2hrKind.Obj;

    public S2hrValue? Get(string key)
    {
        if (ObjMembers is not { } m) return null;
        for (int i = 0; i < m.Length; i++)
            if (string.Equals(m[i].Name, key, StringComparison.Ordinal))
                return m[i].Val;
        return null;
    }

    public static bool ValueEquals(S2hrValue? a, S2hrValue? b)
    {
        if (ReferenceEquals(a, b)) return true;
        if (a is null || b is null || a.Kind != b.Kind) return false;
        switch (a.Kind)
        {
            case S2hrKind.Null:
                return true;
            case S2hrKind.Bool:
                return a.BoolVal == b.BoolVal;
            case S2hrKind.Num:
            case S2hrKind.Str:
                return string.Equals(a.Text, b.Text, StringComparison.Ordinal);
            case S2hrKind.Arr:
            {
                var x = a.ArrItems!;
                var y = b.ArrItems!;
                if (x.Length != y.Length) return false;
                for (int i = 0; i < x.Length; i++)
                    if (!ValueEquals(x[i], y[i])) return false;
                return true;
            }
            case S2hrKind.Obj:
            {
                var x = a.ObjMembers!;
                var y = b.ObjMembers!;
                if (x.Length != y.Length) return false;
                for (int i = 0; i < x.Length; i++)
                    if (!string.Equals(x[i].Name, y[i].Name, StringComparison.Ordinal) || !ValueEquals(x[i].Val, y[i].Val))
                        return false;
                return true;
            }
            default:
                return false;
        }
    }
}

public sealed record S2hrSegmentEntry(int Offset, int Length, byte[] Sha256);

public sealed class S2hrLimits
{
    public int MaxContainerBytes { get; init; } = int.MaxValue;
    public ulong MaxV2Bytes { get; init; } = ulong.MaxValue;
    public int MaxK { get; init; } = S2hrCodec.MaxFormatK;
    public int MaxRows { get; init; } = int.MaxValue;
    public int MaxExtras { get; init; } = int.MaxValue;
    public int MaxDepth { get; init; } = 64;
    public int MaxStringBytes { get; init; } = int.MaxValue;
    public int MaxMemberNameBytes { get; init; } = int.MaxValue;
    public int MaxArrayElements { get; init; } = int.MaxValue;
    public int MaxObjectMembers { get; init; } = int.MaxValue;
    public int MaxSnapshotNodes { get; init; } = int.MaxValue;
    public int MaxTableEntries { get; init; } = int.MaxValue;

    public static readonly S2hrLimits Format = new();
    public static readonly S2hrLimits Untrusted = new()
    {
        MaxContainerBytes = 16_777_216,
        MaxV2Bytes = 209_715_200UL,
        MaxK = 256,
        MaxRows = 100_000,
        MaxExtras = 1_002,
        MaxDepth = 48,
        MaxStringBytes = 8_192,
        MaxMemberNameBytes = 256,
        MaxArrayElements = 100_000,
        MaxObjectMembers = 1_024,
        MaxSnapshotNodes = 65_536,
        MaxTableEntries = 65_536
    };
}

public sealed class S2hrFile
{
    internal byte[] Buffer { get; }
    internal int HeadOffset { get; }
    internal int HeadLength { get; }
    public int K { get; }
    public int RowCount { get; }
    public int ExtraCount { get; }
    public IReadOnlyList<S2hrSegmentEntry> Index { get; }
    public ulong V2Bytes { get; }
    public byte[] V2Sha256 { get; }
    public byte[] TrailerSha256 { get; }
    public int TrailerOffset { get; }

    internal S2hrFile(byte[] buffer, int k, int rowCount, int extraCount, S2hrSegmentEntry[] index,
        ulong v2Bytes, byte[] v2Sha256, byte[] trailerSha256, int trailerOffset, int headOffset, int headLength)
    {
        Buffer = buffer;
        K = k;
        RowCount = rowCount;
        ExtraCount = extraCount;
        Index = index;
        V2Bytes = v2Bytes;
        V2Sha256 = v2Sha256;
        TrailerSha256 = trailerSha256;
        TrailerOffset = trailerOffset;
        HeadOffset = headOffset;
        HeadLength = headLength;
    }

    public S2hrValue DecodeHeadOnly(S2hrLimits? limits = null) =>
        S2hrCodec.DecodeHead(this, null, null, light: true, limits ?? S2hrLimits.Format);
}

public static class S2hrCodec
{
    public const string ContainerSchema = "sts2-human-run-v3";
    public const int DefaultK = 32;
    public const int MaxFormatK = 1 << 20;

    static readonly UTF8Encoding StrictUtf8 = new(encoderShouldEmitUTF8Identifier: false, throwOnInvalidBytes: true);
    static readonly byte[] Magic8 = [0x89, (byte)'S', (byte)'2', (byte)'H', (byte)'R', 0x0D, 0x0A, 0x1A];
    static readonly byte[] Header = [0x89, (byte)'S', (byte)'2', (byte)'H', (byte)'R', 0x0D, 0x0A, 0x1A, 0x03, 0x00];
    static readonly byte[] EndMagic = [(byte)'S', (byte)'2', (byte)'R', (byte)'3'];
    const int FooterLength = 40;

    const byte TNull = 0x00;
    const byte TFalse = 0x01;
    const byte TTrue = 0x02;
    const byte TUint = 0x03;
    const byte TNeg = 0x04;
    const byte TNumText = 0x05;
    const byte TStr = 0x06;
    const byte TArr = 0x07;
    const byte TObj = 0x08;
    const byte THex = 0x09;
    const byte TXref = 0x0B;
    const byte TBefore = 0x0C;
    const byte TAfter = 0x0D;
    const byte TRows = 0x0F;

    const byte IRow = 0x20;
    const byte IExtra = 0x21;

    const byte DSame = 0x30;
    const byte DReplace = 0x31;
    const byte DObjPatch = 0x32;
    const byte DObjRekey = 0x33;
    const byte DArrPatch = 0x34;
    const byte DArrSplice = 0x35;

    public static bool IsS2hr(ReadOnlySpan<byte> bytes) =>
        bytes.Length >= Magic8.Length && bytes[..Magic8.Length].SequenceEqual(Magic8);

    static InvalidDataException Bad(string message) => new("s2hr: " + message);

    // ---------------- RFC 8259 JSON reader (SPEC 2) ----------------

    static readonly S2hrValue[] SmallInts = Enumerable.Range(0, 512)
        .Select(i => S2hrValue.FromNum(i.ToString(System.Globalization.CultureInfo.InvariantCulture)))
        .ToArray();

    sealed class Utf8StringInterner
    {
        readonly string?[] texts = new string?[4096];

        public string Get(ReadOnlySpan<byte> utf8)
        {
            if (utf8.Length == 0) return string.Empty;
            uint h = 2166136261u;
            for (int i = 0; i < utf8.Length; i++) h = (h ^ utf8[i]) * 16777619u;
            int slot = (int)(h & 4095u);
            if (texts[slot] is { } hit && EqualsUtf8(hit, utf8)) return hit;
            string created;
            try { created = StrictUtf8.GetString(utf8); }
            catch (DecoderFallbackException) { throw Bad("json utf-8"); }
            texts[slot] = created;
            return created;
        }

        static bool EqualsUtf8(string s, ReadOnlySpan<byte> utf8)
        {
            if (s.Length == utf8.Length)
            {
                bool ascii = true;
                for (int i = 0; i < utf8.Length; i++)
                {
                    byte b = utf8[i];
                    if (b >= 0x80) { ascii = false; break; }
                    if (s[i] != b) return false;
                }
                if (ascii) return true;
            }
            if (s.Length > 64 || utf8.Length > 64) return false;
            Span<byte> tmp = stackalloc byte[256];
            int n = Encoding.UTF8.GetBytes(s, tmp);
            return n == utf8.Length && tmp[..n].SequenceEqual(utf8);
        }
    }

    sealed class HashingStream : Stream
    {
        readonly IncrementalHash hash = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
        readonly byte[] buffer = System.Buffers.ArrayPool<byte>.Shared.Rent(4096);
        int buffered;
        public ulong BytesWritten { get; private set; }

        public override bool CanRead => false;
        public override bool CanSeek => false;
        public override bool CanWrite => true;
        public override long Length => (long)BytesWritten;
        public override long Position { get => (long)BytesWritten; set => throw new NotSupportedException(); }

        public override void WriteByte(byte value)
        {
            buffer[buffered++] = value;
            BytesWritten++;
            if (buffered == buffer.Length) FlushBuffer();
        }

        public override void Write(ReadOnlySpan<byte> source)
        {
            BytesWritten += (ulong)source.Length;
            if (source.Length <= buffer.Length - buffered)
            {
                source.CopyTo(buffer.AsSpan(buffered));
                buffered += source.Length;
                if (buffered == buffer.Length) FlushBuffer();
                return;
            }
            FlushBuffer();
            if (source.Length >= buffer.Length) hash.AppendData(source);
            else
            {
                source.CopyTo(buffer);
                buffered = source.Length;
            }
        }

        public override void Write(byte[] source, int offset, int count) =>
            Write(source.AsSpan(offset, count));

        void FlushBuffer()
        {
            if (buffered > 0)
            {
                hash.AppendData(buffer.AsSpan(0, buffered));
                buffered = 0;
            }
        }

        public (ulong Length, byte[] Sha256) Finish()
        {
            FlushBuffer();
            return (BytesWritten, hash.GetHashAndReset());
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing)
            {
                hash.Dispose();
                System.Buffers.ArrayPool<byte>.Shared.Return(buffer);
            }
            base.Dispose(disposing);
        }

        public override void Flush() => FlushBuffer();
        public override int Read(byte[] b, int o, int c) => throw new NotSupportedException();
        public override long Seek(long o, SeekOrigin origin) => throw new NotSupportedException();
        public override void SetLength(long value) => throw new NotSupportedException();
    }

    ref struct JsonReader
    {
        readonly ReadOnlySpan<byte> b;
        public int P;
        readonly int maxDepth;
        readonly Utf8StringInterner? interner;

        public JsonReader(ReadOnlySpan<byte> bytes, int maxDepth = 64, Utf8StringInterner? interner = null)
        {
            b = bytes;
            P = 0;
            this.maxDepth = maxDepth;
            this.interner = interner;
        }

        public void SkipWs()
        {
            while (P < b.Length && b[P] is (byte)' ' or (byte)'\t' or (byte)'\n' or (byte)'\r')
                P++;
        }

        S2hrValue Literal(ReadOnlySpan<byte> lit, S2hrValue val)
        {
            if (b.Length - P < lit.Length || !b.Slice(P, lit.Length).SequenceEqual(lit))
                throw Bad($"json literal at {P}");
            P += lit.Length;
            return val;
        }

        void Digits()
        {
            int start = P;
            while (P < b.Length && b[P] is >= (byte)'0' and <= (byte)'9') P++;
            if (P == start) throw Bad($"json number at {start}");
        }

        void ScanNumber()
        {
            int start = P;
            if (P < b.Length && b[P] == (byte)'-') P++;
            if (P >= b.Length) throw Bad($"json number at {start}");
            if (b[P] == (byte)'0') P++;
            else if (b[P] is >= (byte)'1' and <= (byte)'9') Digits();
            else throw Bad($"json number at {start}");

            if (P < b.Length && b[P] == (byte)'.')
            {
                P++;
                Digits();
            }
            if (P < b.Length && b[P] is (byte)'e' or (byte)'E')
            {
                P++;
                if (P < b.Length && b[P] is (byte)'+' or (byte)'-') P++;
                Digits();
            }
        }

        public S2hrValue Number()
        {
            int start = P;
            ScanNumber();
            var span = b.Slice(start, P - start);
            if (span.Length is >= 1 and <= 3 && span[0] is >= (byte)'0' and <= (byte)'9')
            {
                int val = 0;
                bool digitsOnly = true;
                for (int i = 0; i < span.Length; i++)
                {
                    if (span[i] is < (byte)'0' or > (byte)'9') { digitsOnly = false; break; }
                    val = val * 10 + (span[i] - '0');
                }
                if (digitsOnly && val < SmallInts.Length) return SmallInts[val];
            }
            string lex = interner is not null && span.Length <= 32
                ? interner.Get(span)
                : StrictUtf8.GetString(span);
            return S2hrValue.FromNum(lex);
        }

        uint Hex4()
        {
            if (b.Length - P < 4) throw Bad("json \\u escape");
            uint acc = 0;
            for (int i = 0; i < 4; i++)
            {
                byte c = b[P++];
                uint d = c switch
                {
                    >= (byte)'0' and <= (byte)'9' => (uint)(c - '0'),
                    >= (byte)'a' and <= (byte)'f' => (uint)(c - 'a' + 10),
                    >= (byte)'A' and <= (byte)'F' => (uint)(c - 'A' + 10),
                    _ => throw Bad("json \\u escape")
                };
                acc = (acc << 4) | d;
            }
            return acc;
        }

        public string ReadString()
        {
            P++; // skip opening '"'
            int firstStart = P;
            while (P < b.Length && b[P] != (byte)'"' && b[P] != (byte)'\\' && b[P] >= 0x20)
                P++;
            if (P < b.Length && b[P] == (byte)'"')
            {
                var raw = b.Slice(firstStart, P - firstStart);
                P++;
                if (interner is not null && raw.Length <= 64) return interner.Get(raw);
                try { return StrictUtf8.GetString(raw); }
                catch (DecoderFallbackException) { throw Bad("json utf-8"); }
            }

            var sb = new StringBuilder();
            P = firstStart;
            while (true)
            {
                int start = P;
                while (P < b.Length && b[P] != (byte)'"' && b[P] != (byte)'\\' && b[P] >= 0x20)
                    P++;
                if (P > start)
                {
                    try { sb.Append(StrictUtf8.GetString(b.Slice(start, P - start))); }
                    catch (DecoderFallbackException) { throw Bad("json utf-8"); }
                }
                if (P >= b.Length) throw Bad($"json string at {P}");
                byte cur = b[P++];
                if (cur == (byte)'"') return sb.ToString();
                if (cur != (byte)'\\') throw Bad($"json string control char at {P - 1}");
                if (P >= b.Length) throw Bad("json escape");
                byte esc = b[P++];
                switch (esc)
                {
                    case (byte)'"': sb.Append('"'); break;
                    case (byte)'\\': sb.Append('\\'); break;
                    case (byte)'/': sb.Append('/'); break;
                    case (byte)'b': sb.Append('\b'); break;
                    case (byte)'f': sb.Append('\f'); break;
                    case (byte)'n': sb.Append('\n'); break;
                    case (byte)'r': sb.Append('\r'); break;
                    case (byte)'t': sb.Append('\t'); break;
                    case (byte)'u':
                    {
                        uint hi = Hex4();
                        uint cp;
                        if (hi is >= 0xD800 and < 0xDC00)
                        {
                            if (b.Length - P < 2 || b[P] != (byte)'\\' || b[P + 1] != (byte)'u')
                                throw Bad("json lone surrogate");
                            P += 2;
                            uint lo = Hex4();
                            if (lo is < 0xDC00 or >= 0xE000)
                                throw Bad("json lone surrogate");
                            cp = 0x10000u + ((hi - 0xD800u) << 10) + (lo - 0xDC00u);
                        }
                        else if (hi is >= 0xDC00 and < 0xE000)
                        {
                            throw Bad("json lone surrogate");
                        }
                        else cp = hi;
                        if (!Rune.TryCreate((int)cp, out var rune))
                            throw Bad("json invalid scalar");
                        sb.Append(rune.ToString());
                        break;
                    }
                    default:
                        throw Bad("json escape");
                }
            }
        }

        void SkipString()
        {
            P++;
            while (true)
            {
                while (P < b.Length && b[P] != (byte)'"' && b[P] != (byte)'\\' && b[P] >= 0x20)
                    P++;
                if (P >= b.Length) throw Bad($"json string at {P}");
                byte cur = b[P++];
                if (cur == (byte)'"') return;
                if (cur != (byte)'\\') throw Bad($"json string control char at {P - 1}");
                if (P >= b.Length) throw Bad("json escape");
                byte esc = b[P++];
                switch (esc)
                {
                    case (byte)'"' or (byte)'\\' or (byte)'/' or (byte)'b' or (byte)'f' or (byte)'n' or (byte)'r' or (byte)'t':
                        break;
                    case (byte)'u':
                    {
                        uint hi = Hex4();
                        uint cp;
                        if (hi is >= 0xD800 and < 0xDC00)
                        {
                            if (b.Length - P < 2 || b[P] != (byte)'\\' || b[P + 1] != (byte)'u')
                                throw Bad("json lone surrogate");
                            P += 2;
                            uint lo = Hex4();
                            if (lo is < 0xDC00 or >= 0xE000)
                                throw Bad("json lone surrogate");
                            cp = 0x10000u + ((hi - 0xD800u) << 10) + (lo - 0xDC00u);
                        }
                        else if (hi is >= 0xDC00 and < 0xE000)
                        {
                            throw Bad("json lone surrogate");
                        }
                        else cp = hi;
                        if (!Rune.TryCreate((int)cp, out _))
                            throw Bad("json invalid scalar");
                        break;
                    }
                    default:
                        throw Bad("json escape");
                }
            }
        }

        public void SkipValue(int depth)
        {
            if (depth > maxDepth) throw Bad("json depth");
            SkipWs();
            if (P >= b.Length) throw Bad($"json value at {P}");
            switch (b[P])
            {
                case (byte)'n': _ = Literal("null"u8, S2hrValue.Null); break;
                case (byte)'t': _ = Literal("true"u8, S2hrValue.True); break;
                case (byte)'f': _ = Literal("false"u8, S2hrValue.False); break;
                case (byte)'"': SkipString(); break;
                case (byte)'-' or (>= (byte)'0' and <= (byte)'9'): ScanNumber(); break;
                case (byte)'[':
                {
                    P++;
                    SkipWs();
                    if (P < b.Length && b[P] == (byte)']') { P++; break; }
                    while (true)
                    {
                        SkipValue(depth + 1);
                        SkipWs();
                        if (P >= b.Length) throw Bad($"json array at {P}");
                        byte c = b[P++];
                        if (c == (byte)']') break;
                        if (c != (byte)',') throw Bad($"json array at {P - 1}");
                    }
                    break;
                }
                case (byte)'{':
                {
                    P++;
                    SkipWs();
                    if (P < b.Length && b[P] == (byte)'}') { P++; break; }
                    while (true)
                    {
                        SkipWs();
                        if (P >= b.Length || b[P] != (byte)'"') throw Bad($"json member name at {P}");
                        SkipString();
                        SkipWs();
                        if (P >= b.Length || b[P] != (byte)':') throw Bad($"json ':' at {P}");
                        P++;
                        SkipValue(depth + 1);
                        SkipWs();
                        if (P >= b.Length) throw Bad($"json object at {P}");
                        byte c = b[P++];
                        if (c == (byte)'}') break;
                        if (c != (byte)',') throw Bad($"json object at {P - 1}");
                    }
                    break;
                }
                default:
                    throw Bad($"json value at {P}");
            }
        }

        public List<(int Offset, int Length)> ScanArrayElementSlices(int depth)
        {
            if (depth > maxDepth) throw Bad("json depth");
            P++; // '['
            SkipWs();
            var slices = new List<(int Offset, int Length)>();
            if (P < b.Length && b[P] == (byte)']') { P++; return slices; }
            while (true)
            {
                SkipWs();
                int elemStart = P;
                SkipValue(depth + 1);
                slices.Add((elemStart, P - elemStart));
                SkipWs();
                if (P >= b.Length) throw Bad($"json array at {P}");
                byte c = b[P++];
                if (c == (byte)']') return slices;
                if (c != (byte)',') throw Bad($"json array at {P - 1}");
            }
        }

        public S2hrValue Value(int depth)
        {
            if (depth > maxDepth) throw Bad("json depth");
            SkipWs();
            if (P >= b.Length) throw Bad($"json value at {P}");
            return b[P] switch
            {
                (byte)'n' => Literal("null"u8, S2hrValue.Null),
                (byte)'t' => Literal("true"u8, S2hrValue.True),
                (byte)'f' => Literal("false"u8, S2hrValue.False),
                (byte)'"' => S2hrValue.FromStr(ReadString()),
                (byte)'-' or (>= (byte)'0' and <= (byte)'9') => Number(),
                (byte)'[' => ReadArray(depth),
                (byte)'{' => ReadObject(depth),
                _ => throw Bad($"json value at {P}")
            };
        }

        S2hrValue ReadArray(int depth)
        {
            P++;
            SkipWs();
            if (P < b.Length && b[P] == (byte)']') { P++; return S2hrValue.FromArr([]); }
            var items = new List<S2hrValue>();
            while (true)
            {
                items.Add(Value(depth + 1));
                SkipWs();
                if (P >= b.Length) throw Bad($"json array at {P}");
                byte c = b[P++];
                if (c == (byte)']') return S2hrValue.FromArr(items.ToArray());
                if (c != (byte)',') throw Bad($"json array at {P - 1}");
            }
        }

        S2hrValue ReadObject(int depth)
        {
            P++;
            SkipWs();
            if (P < b.Length && b[P] == (byte)'}') { P++; return S2hrValue.FromObj([]); }
            var members = new List<(string Name, S2hrValue Val)>();
            HashSet<string>? seen = null;
            while (true)
            {
                SkipWs();
                if (P >= b.Length || b[P] != (byte)'"') throw Bad($"json member name at {P}");
                string key = ReadString();
                if (seen is not null)
                {
                    if (!seen.Add(key)) throw Bad("json duplicate member");
                }
                else
                {
                    for (int i = 0; i < members.Count; i++)
                        if (string.Equals(members[i].Name, key, StringComparison.Ordinal))
                            throw Bad("json duplicate member");
                    if (members.Count == 16)
                    {
                        seen = new HashSet<string>(32, StringComparer.Ordinal) { key };
                        for (int i = 0; i < members.Count; i++) seen.Add(members[i].Name);
                    }
                }
                SkipWs();
                if (P >= b.Length || b[P] != (byte)':') throw Bad($"json ':' at {P}");
                P++;
                var val = Value(depth + 1);
                members.Add((key, val));
                SkipWs();
                if (P >= b.Length) throw Bad($"json object at {P}");
                byte c = b[P++];
                if (c == (byte)'}') return S2hrValue.FromObj(members.ToArray());
                if (c != (byte)',') throw Bad($"json object at {P - 1}");
            }
        }
    }

    public static S2hrValue ParseJson(ReadOnlySpan<byte> utf8Json)
    {
        try { _ = StrictUtf8.GetCharCount(utf8Json); }
        catch (DecoderFallbackException) { throw Bad("json utf-8"); }
        var interner = new Utf8StringInterner();
        var reader = new JsonReader(utf8Json, 64, interner);
        var val = reader.Value(0);
        reader.SkipWs();
        if (reader.P != utf8Json.Length) throw Bad("json trailing bytes");
        return val;
    }

    // ---------------- Canonical v2 JSON writer (SPEC 3) ----------------

    static readonly byte[] HexUpper = "0123456789ABCDEF"u8.ToArray();

    static void WriteHexEscape(Stream outStream, ushort codeUnit)
    {
        Span<byte> esc =
        [
            (byte)'\\',
            (byte)'u',
            HexUpper[(codeUnit >> 12) & 0xF],
            HexUpper[(codeUnit >> 8) & 0xF],
            HexUpper[(codeUnit >> 4) & 0xF],
            HexUpper[codeUnit & 0xF]
        ];
        outStream.Write(esc);
    }

    static void WriteCanonicalString(string s, Stream outStream)
    {
        outStream.WriteByte((byte)'"');
        for (int i = 0; i < s.Length; i++)
        {
            char c = s[i];
            if (char.IsSurrogate(c))
            {
                if (!char.IsHighSurrogate(c) || i + 1 >= s.Length || !char.IsLowSurrogate(s[i + 1]))
                    throw Bad("lone surrogate in string");
                WriteHexEscape(outStream, c);
                WriteHexEscape(outStream, s[++i]);
                continue;
            }
            switch (c)
            {
                case '\\': outStream.Write("\\\\"u8); break;
                case '\b': outStream.Write("\\b"u8); break;
                case '\t': outStream.Write("\\t"u8); break;
                case '\n': outStream.Write("\\n"u8); break;
                case '\f': outStream.Write("\\f"u8); break;
                case '\r': outStream.Write("\\r"u8); break;
                case '"':
                case '&':
                case '\'':
                case '+':
                case '<':
                case '>':
                case '`':
                    WriteHexEscape(outStream, c);
                    break;
                default:
                    if (c < 0x20 || c >= 0x7F) WriteHexEscape(outStream, c);
                    else outStream.WriteByte((byte)c);
                    break;
            }
        }
        outStream.WriteByte((byte)'"');
    }

    public static void WriteCanonicalV2(S2hrValue v, Stream outStream)
    {
        switch (v.Kind)
        {
            case S2hrKind.Null:
                outStream.Write("null"u8);
                break;
            case S2hrKind.Bool:
                outStream.Write(v.BoolVal ? "true"u8 : "false"u8);
                break;
            case S2hrKind.Num:
            {
                string lex = v.Text!;
                Span<byte> tmp = lex.Length <= 64 ? stackalloc byte[lex.Length] : new byte[lex.Length];
                int written = StrictUtf8.GetBytes(lex, tmp);
                outStream.Write(tmp[..written]);
                break;
            }
            case S2hrKind.Str:
                WriteCanonicalString(v.Text!, outStream);
                break;
            case S2hrKind.Arr:
            {
                outStream.WriteByte((byte)'[');
                var a = v.ArrItems!;
                for (int i = 0; i < a.Length; i++)
                {
                    if (i > 0) outStream.WriteByte((byte)',');
                    WriteCanonicalV2(a[i], outStream);
                }
                outStream.WriteByte((byte)']');
                break;
            }
            case S2hrKind.Obj:
            {
                outStream.WriteByte((byte)'{');
                var m = v.ObjMembers!;
                for (int i = 0; i < m.Length; i++)
                {
                    if (i > 0) outStream.WriteByte((byte)',');
                    WriteCanonicalString(m[i].Name, outStream);
                    outStream.WriteByte((byte)':');
                    WriteCanonicalV2(m[i].Val, outStream);
                }
                outStream.WriteByte((byte)'}');
                break;
            }
        }
    }

    public static byte[] ToV2Bytes(S2hrValue v)
    {
        using var ms = new MemoryStream();
        WriteCanonicalV2(v, ms);
        return ms.ToArray();
    }

    // ---------------- Primitives & String Table (SPEC 4 & 5) ----------------

    static void WriteUv(List<byte> outBytes, ulong n)
    {
        while (true)
        {
            byte b = (byte)(n & 0x7FUL);
            n >>= 7;
            if (n == 0)
            {
                outBytes.Add(b);
                return;
            }
            outBytes.Add((byte)(b | 0x80));
        }
    }

    sealed class BinReader(byte[] buf, int offset, int length)
    {
        readonly byte[] b = buf;
        readonly int end = offset + length;
        public int P = offset;

        public int Remaining => end - P;

        public byte U8()
        {
            if (P >= end) throw Bad("truncated");
            return b[P++];
        }

        public byte Peek()
        {
            if (P >= end) throw Bad("truncated");
            return b[P];
        }

        public ulong Uv()
        {
            ulong n = 0;
            for (int i = 0; i < 10; i++)
            {
                byte x = U8();
                if (i == 9 && x > 1) break;
                n |= (ulong)(x & 0x7F) << (7 * i);
                if ((x & 0x80) == 0)
                {
                    if (x == 0 && i > 0) throw Bad("non-minimal varint");
                    return n;
                }
            }
            throw Bad("varint overflow");
        }

        public int Count(int maxAllowed = int.MaxValue)
        {
            ulong n = Uv();
            if (n > (ulong)Remaining || n > (ulong)maxAllowed)
                throw Bad("count exceeds limit or input");
            return (int)n;
        }

        public ReadOnlySpan<byte> Bytes(int n)
        {
            if (n < 0 || n > Remaining) throw Bad("truncated");
            var s = b.AsSpan(P, n);
            P += n;
            return s;
        }

        public byte[] Hash()
        {
            return Bytes(32).ToArray();
        }

        public bool Flag() => U8() switch
        {
            0 => false,
            1 => true,
            var x => throw Bad($"flag 0x{x:x2}")
        };
    }

    sealed class StringTab
    {
        readonly Dictionary<string, ulong> map = new(StringComparer.Ordinal);
        readonly List<string> list = [];

        public ulong Id(string s)
        {
            if (map.TryGetValue(s, out ulong id)) return id;
            id = (ulong)list.Count;
            map.Add(s, id);
            list.Add(s);
            return id;
        }

        public void WriteTo(List<byte> outBytes)
        {
            WriteUv(outBytes, (ulong)list.Count);
            foreach (string s in list)
            {
                byte[] utf8;
                try { utf8 = StrictUtf8.GetBytes(s); }
                catch (EncoderFallbackException) { throw Bad("invalid utf-16 string"); }
                WriteUv(outBytes, (ulong)utf8.Length);
                outBytes.AddRange(utf8);
            }
        }
    }

    static (string Text, int ByteLen)[] ReadTable(BinReader r, S2hrLimits limits)
    {
        int n = r.Count(limits.MaxTableEntries);
        var seen = new HashSet<string>(StringComparer.Ordinal);
        var table = new (string, int)[n];
        for (int i = 0; i < n; i++)
        {
            int byteLen = r.Count(limits.MaxStringBytes);
            string s;
            try { s = StrictUtf8.GetString(r.Bytes(byteLen)); }
            catch (DecoderFallbackException) { throw Bad("string table utf-8"); }
            if (!seen.Add(s)) throw Bad("string table duplicate");
            table[i] = (s, byteLen);
        }
        return table;
    }

    static (string Text, int ByteLen) TableEntry((string Text, int ByteLen)[] table, ulong id)
    {
        if (id >= (ulong)table.Length) throw Bad("string id");
        return table[(int)id];
    }

    static bool TryCanonUint(string s, out ulong u)
    {
        u = 0;
        if (s.Length == 0 || (s.Length > 1 && s[0] == '0')) return false;
        for (int i = 0; i < s.Length; i++)
            if (s[i] is < '0' or > '9') return false;
        return ulong.TryParse(s, NumberStyles.None, CultureInfo.InvariantCulture, out u);
    }

    static bool TryCanonNeg(string s, out ulong u)
    {
        u = 0;
        return s.Length > 1 && s[0] == '-' && TryCanonUint(s[1..], out u) && u > 0;
    }

    static bool IsLowerHex(string s)
    {
        if (s.Length < 32 || (s.Length & 1) != 0) return false;
        for (int i = 0; i < s.Length; i++)
        {
            char c = s[i];
            if (!((c >= '0' && c <= '9') || (c >= 'a' && c <= 'f'))) return false;
        }
        return true;
    }

    static bool IsJsonNumber(string s)
    {
        if (s.Length == 0) return false;
        for (int i = 0; i < s.Length; i++)
            if (s[i] > 0x7F) return false;
        byte[] ascii = StrictUtf8.GetBytes(s);
        try
        {
            var jr = new JsonReader(ascii);
            _ = jr.Number();
            return jr.P == ascii.Length;
        }
        catch (InvalidDataException)
        {
            return false;
        }
    }

    static byte HexNibble(char c) => (byte)(c <= '9' ? c - '0' : c - 'a' + 10);

    static void EncVal(S2hrValue v, StringTab t, List<byte> outBytes)
    {
        switch (v.Kind)
        {
            case S2hrKind.Null:
                outBytes.Add(TNull);
                break;
            case S2hrKind.Bool:
                outBytes.Add(v.BoolVal ? TTrue : TFalse);
                break;
            case S2hrKind.Num:
            {
                string n = v.Text!;
                if (TryCanonUint(n, out ulong u))
                {
                    outBytes.Add(TUint);
                    WriteUv(outBytes, u);
                }
                else if (TryCanonNeg(n, out ulong neg))
                {
                    outBytes.Add(TNeg);
                    WriteUv(outBytes, neg);
                }
                else
                {
                    outBytes.Add(TNumText);
                    WriteUv(outBytes, t.Id(n));
                }
                break;
            }
            case S2hrKind.Str:
            {
                string s = v.Text!;
                if (IsLowerHex(s))
                {
                    outBytes.Add(THex);
                    WriteUv(outBytes, (ulong)(s.Length / 2));
                    for (int i = 0; i < s.Length; i += 2)
                        outBytes.Add((byte)((HexNibble(s[i]) << 4) | HexNibble(s[i + 1])));
                }
                else
                {
                    outBytes.Add(TStr);
                    WriteUv(outBytes, t.Id(s));
                }
                break;
            }
            case S2hrKind.Arr:
            {
                var a = v.ArrItems!;
                outBytes.Add(TArr);
                WriteUv(outBytes, (ulong)a.Length);
                for (int i = 0; i < a.Length; i++)
                    EncVal(a[i], t, outBytes);
                break;
            }
            case S2hrKind.Obj:
            {
                var m = v.ObjMembers!;
                outBytes.Add(TObj);
                WriteUv(outBytes, (ulong)m.Length);
                for (int i = 0; i < m.Length; i++)
                {
                    WriteUv(outBytes, t.Id(m[i].Name));
                    EncVal(m[i].Val, t, outBytes);
                }
                break;
            }
        }
    }

    static S2hrValue DecVal(BinReader r, (string Text, int ByteLen)[] t, S2hrLimits limits, int depth, ref int nodes)
    {
        if (depth > limits.MaxDepth) throw Bad("nesting depth");
        if (++nodes > limits.MaxSnapshotNodes) throw Bad("snapshot node limit");
        byte tag = r.U8();
        switch (tag)
        {
            case TNull: return S2hrValue.Null;
            case TFalse: return S2hrValue.False;
            case TTrue: return S2hrValue.True;
            case TUint: return S2hrValue.FromNum(r.Uv().ToString(CultureInfo.InvariantCulture));
            case TNeg:
            {
                ulong u = r.Uv();
                if (u == 0) throw Bad("negative zero");
                return S2hrValue.FromNum("-" + u.ToString(CultureInfo.InvariantCulture));
            }
            case TNumText:
            {
                var (s, _) = TableEntry(t, r.Uv());
                if (!IsJsonNumber(s) || TryCanonUint(s, out _) || TryCanonNeg(s, out _))
                    throw Bad("number text");
                return S2hrValue.FromNum(s);
            }
            case TStr:
                return S2hrValue.FromStr(TableEntry(t, r.Uv()).Text);
            case THex:
            {
                int maxHexBytes = limits.MaxStringBytes == int.MaxValue ? int.MaxValue : limits.MaxStringBytes / 2;
                int n = r.Count(maxHexBytes);
                if (n < 16) throw Bad("hex length");
                return S2hrValue.FromStr(Convert.ToHexStringLower(r.Bytes(n)));
            }
            case TArr:
            {
                int n = r.Count(limits.MaxArrayElements);
                var a = new S2hrValue[n];
                for (int i = 0; i < n; i++)
                    a[i] = DecVal(r, t, limits, depth + 1, ref nodes);
                return S2hrValue.FromArr(a);
            }
            case TObj:
            {
                int currentNodes = nodes;
                var m = DecMembers(r, t, limits, _ => DecVal(r, t, limits, depth + 1, ref currentNodes));
                nodes = currentNodes;
                return S2hrValue.FromObj(m);
            }
            default:
                throw Bad($"value tag 0x{tag:x2}");
        }
    }

    static (string Name, S2hrValue Val)[] DecMembers(BinReader r, (string Text, int ByteLen)[] t, S2hrLimits limits,
        Func<string, S2hrValue> readVal)
    {
        int n = r.Count(limits.MaxObjectMembers);
        var m = new (string, S2hrValue)[n];
        var seen = new HashSet<string>(StringComparer.Ordinal);
        for (int i = 0; i < n; i++)
        {
            var (name, byteLen) = TableEntry(t, r.Uv());
            if (byteLen > limits.MaxMemberNameBytes) throw Bad("member name length");
            if (!seen.Add(name)) throw Bad("duplicate member");
            m[i] = (name, readVal(name));
        }
        return m;
    }

    // ---------------- Deltas (SPEC 6) ----------------

    static void EncDelta(S2hrValue? basis, S2hrValue target, StringTab t, List<byte> outBytes)
    {
        if (basis is null)
        {
            outBytes.Add(DReplace);
            EncVal(target, t, outBytes);
            return;
        }
        if (S2hrValue.ValueEquals(basis, target))
        {
            outBytes.Add(DSame);
            return;
        }
        if (basis.Kind == S2hrKind.Obj && target.Kind == S2hrKind.Obj)
        {
            var x = basis.ObjMembers!;
            var y = target.ObjMembers!;
            bool sameKeys = x.Length == y.Length;
            if (sameKeys)
            {
                for (int i = 0; i < x.Length; i++)
                {
                    if (!string.Equals(x[i].Name, y[i].Name, StringComparison.Ordinal))
                    {
                        sameKeys = false;
                        break;
                    }
                }
            }
            if (sameKeys)
            {
                outBytes.Add(DObjPatch);
                var changed = new List<int>();
                for (int i = 0; i < x.Length; i++)
                    if (!S2hrValue.ValueEquals(x[i].Val, y[i].Val))
                        changed.Add(i);
                WriteUv(outBytes, (ulong)changed.Count);
                foreach (int idx in changed)
                {
                    WriteUv(outBytes, (ulong)idx);
                    EncDelta(x[idx].Val, y[idx].Val, t, outBytes);
                }
            }
            else
            {
                outBytes.Add(DObjRekey);
                WriteUv(outBytes, (ulong)y.Length);
                for (int i = 0; i < y.Length; i++)
                {
                    WriteUv(outBytes, t.Id(y[i].Name));
                    EncDelta(basis.Get(y[i].Name), y[i].Val, t, outBytes);
                }
            }
            return;
        }
        if (basis.Kind == S2hrKind.Arr && target.Kind == S2hrKind.Arr)
        {
            var x = basis.ArrItems!;
            var y = target.ArrItems!;
            if (x.Length == y.Length)
            {
                outBytes.Add(DArrPatch);
                var changed = new List<int>();
                for (int i = 0; i < x.Length; i++)
                    if (!S2hrValue.ValueEquals(x[i], y[i]))
                        changed.Add(i);
                WriteUv(outBytes, (ulong)changed.Count);
                foreach (int idx in changed)
                {
                    WriteUv(outBytes, (ulong)idx);
                    EncDelta(x[idx], y[idx], t, outBytes);
                }
            }
            else
            {
                int minLen = Math.Min(x.Length, y.Length);
                int p = 0;
                while (p < minLen && S2hrValue.ValueEquals(x[p], y[p])) p++;
                int s = 0;
                while (s < minLen - p && S2hrValue.ValueEquals(x[x.Length - 1 - s], y[y.Length - 1 - s])) s++;
                outBytes.Add(DArrSplice);
                WriteUv(outBytes, (ulong)p);
                WriteUv(outBytes, (ulong)s);
                int inserted = y.Length - p - s;
                WriteUv(outBytes, (ulong)inserted);
                for (int i = p; i < y.Length - s; i++)
                    EncVal(y[i], t, outBytes);
            }
            return;
        }
        outBytes.Add(DReplace);
        EncVal(target, t, outBytes);
    }

    static int CountNodes(S2hrValue v, int cap)
    {
        int total = 1;
        if (total > cap) throw Bad("snapshot node limit");
        if (v.Kind == S2hrKind.Arr)
        {
            foreach (var item in v.ArrItems!)
            {
                total += CountNodes(item, cap - total);
                if (total > cap) throw Bad("snapshot node limit");
            }
        }
        else if (v.Kind == S2hrKind.Obj)
        {
            foreach (var (_, val) in v.ObjMembers!)
            {
                total += CountNodes(val, cap - total);
                if (total > cap) throw Bad("snapshot node limit");
            }
        }
        return total;
    }

    static S2hrValue DecDelta(S2hrValue? basis, BinReader r, (string Text, int ByteLen)[] t, S2hrLimits limits, int depth)
    {
        if (depth > limits.MaxDepth) throw Bad("nesting depth");
        byte tag = r.U8();
        if (tag == DReplace)
        {
            int replaceNodes = 0;
            return DecVal(r, t, limits, depth, ref replaceNodes);
        }
        if (basis is null) throw Bad("delta without a base");
        switch (tag)
        {
            case DSame:
                return basis;
            case DObjPatch:
            {
                if (basis.Kind != S2hrKind.Obj) throw Bad("object patch base");
                var x = basis.ObjMembers!;
                var y = ((string Name, S2hrValue Val)[])x.Clone();
                int m = r.Count(limits.MaxObjectMembers);
                ulong next = 0;
                for (int k = 0; k < m; k++)
                {
                    ulong idx = r.Uv();
                    if (idx < next || idx >= (ulong)x.Length) throw Bad("object patch index");
                    next = idx + 1;
                    int i = (int)idx;
                    y[i] = (x[i].Name, DecDelta(x[i].Val, r, t, limits, depth + 1));
                }
                var res = S2hrValue.FromObj(y);
                if (limits.MaxSnapshotNodes < int.MaxValue) _ = CountNodes(res, limits.MaxSnapshotNodes);
                return res;
            }
            case DObjRekey:
            {
                if (basis.Kind != S2hrKind.Obj) throw Bad("object rekey base");
                var res = S2hrValue.FromObj(DecMembers(r, t, limits, name => DecDelta(basis.Get(name), r, t, limits, depth + 1)));
                if (limits.MaxSnapshotNodes < int.MaxValue) _ = CountNodes(res, limits.MaxSnapshotNodes);
                return res;
            }
            case DArrPatch:
            {
                if (basis.Kind != S2hrKind.Arr) throw Bad("array patch base");
                var x = basis.ArrItems!;
                var y = (S2hrValue[])x.Clone();
                int m = r.Count(limits.MaxArrayElements);
                ulong next = 0;
                for (int k = 0; k < m; k++)
                {
                    ulong idx = r.Uv();
                    if (idx < next || idx >= (ulong)x.Length) throw Bad("array patch index");
                    next = idx + 1;
                    int i = (int)idx;
                    y[i] = DecDelta(x[i], r, t, limits, depth + 1);
                }
                var res = S2hrValue.FromArr(y);
                if (limits.MaxSnapshotNodes < int.MaxValue) _ = CountNodes(res, limits.MaxSnapshotNodes);
                return res;
            }
            case DArrSplice:
            {
                if (basis.Kind != S2hrKind.Arr) throw Bad("array splice base");
                var x = basis.ArrItems!;
                ulong p = r.Uv(), s = r.Uv();
                if (p > (ulong)x.Length || s > (ulong)x.Length - p) throw Bad("array splice range");
                int n = r.Count(limits.MaxArrayElements);
                long totalLen = (long)p + n + (long)s;
                if (totalLen > limits.MaxArrayElements) throw Bad("array element limit");
                var y = new S2hrValue[(int)totalLen];
                int pi = (int)p, si = (int)s;
                Array.Copy(x, 0, y, 0, pi);
                int insNodes = 0;
                for (int k = 0; k < n; k++)
                    y[pi + k] = DecVal(r, t, limits, depth + 1, ref insNodes);
                Array.Copy(x, x.Length - si, y, pi + n, si);
                var res = S2hrValue.FromArr(y);
                if (limits.MaxSnapshotNodes < int.MaxValue) _ = CountNodes(res, limits.MaxSnapshotNodes);
                return res;
            }
            default:
                throw Bad($"delta tag 0x{tag:x2}");
        }
    }

    // ---------------- Snapshots & Rows (SPEC 7) ----------------

    sealed class Registers
    {
        public S2hrValue? C;
        public S2hrValue? G;
    }

    static (S2hrValue Digest, S2hrValue? Replay) SplitReplay(S2hrValue v)
    {
        if (v.ObjMembers is { Length: > 0 } m &&
            string.Equals(m[^1].Name, "replay", StringComparison.Ordinal) &&
            m[^1].Val.IsObj)
        {
            var head = new (string, S2hrValue)[m.Length - 1];
            Array.Copy(m, 0, head, 0, m.Length - 1);
            return (S2hrValue.FromObj(head), m[^1].Val);
        }
        return (v, null);
    }

    static void EncGsnap(S2hrValue v, Registers reg, StringTab t, List<byte> outBytes)
    {
        var (digest, replay) = SplitReplay(v);
        EncDelta(reg.G, digest, t, outBytes);
        reg.G = digest;
        if (replay is null)
        {
            outBytes.Add(0);
        }
        else
        {
            outBytes.Add(1);
            EncDelta(reg.C, replay, t, outBytes);
            reg.C = replay;
        }
    }

    static S2hrValue DecGsnap(Registers reg, BinReader r, (string Text, int ByteLen)[] t, S2hrLimits limits)
    {
        var digest = DecDelta(reg.G, r, t, limits, 0);
        if (!digest.IsObj) throw Bad("digest snapshot is not an object");
        reg.G = digest;
        if (!r.Flag()) return digest;
        var c = DecDelta(reg.C, r, t, limits, 0);
        if (!c.IsObj || digest.Get("replay") is not null) throw Bad("replay snapshot");
        if (digest.ObjMembers!.Length + 1 > limits.MaxObjectMembers) throw Bad("object member limit");
        reg.C = c;
        var m = new (string, S2hrValue)[digest.ObjMembers.Length + 1];
        Array.Copy(digest.ObjMembers, 0, m, 0, digest.ObjMembers.Length);
        m[^1] = ("replay", c);
        return S2hrValue.FromObj(m);
    }

    static void EncRow(S2hrValue row, Registers reg, StringTab t, List<byte> outBytes)
    {
        if (row.ObjMembers is not { } m) throw Bad("action row is not an object");
        S2hrValue? FindObjSlot(string name)
        {
            for (int i = 0; i < m.Length; i++)
                if (string.Equals(m[i].Name, name, StringComparison.Ordinal) && m[i].Val.IsObj)
                    return m[i].Val;
            return null;
        }

        outBytes.Add(IRow);
        if (FindObjSlot("before") is { } before)
        {
            outBytes.Add(1);
            EncDelta(reg.C, before, t, outBytes);
            reg.C = before;
        }
        else outBytes.Add(0);

        if (FindObjSlot("after") is { } after)
        {
            outBytes.Add(1);
            EncGsnap(after, reg, t, outBytes);
        }
        else outBytes.Add(0);

        WriteUv(outBytes, (ulong)m.Length);
        for (int i = 0; i < m.Length; i++)
        {
            var (k, v) = m[i];
            WriteUv(outBytes, t.Id(k));
            if (v.IsObj && string.Equals(k, "before", StringComparison.Ordinal)) outBytes.Add(TBefore);
            else if (v.IsObj && string.Equals(k, "after", StringComparison.Ordinal)) outBytes.Add(TAfter);
            else EncVal(v, t, outBytes);
        }
    }

    static S2hrValue DecRow(Registers reg, BinReader r, (string Text, int ByteLen)[] t, S2hrLimits limits)
    {
        S2hrValue? before = null;
        if (r.Flag())
        {
            var c = DecDelta(reg.C, r, t, limits, 0);
            if (!c.IsObj) throw Bad("before snapshot is not an object");
            reg.C = c;
            before = c;
        }
        S2hrValue? after = r.Flag() ? DecGsnap(reg, r, t, limits) : null;
        int rowNodes = 1;
        var m = DecMembers(r, t, limits, _ =>
        {
            byte next = r.Peek();
            if (next == TBefore)
            {
                r.P++;
                var v = before ?? throw Bad("before slot");
                before = null;
                return v;
            }
            if (next == TAfter)
            {
                r.P++;
                var v = after ?? throw Bad("after slot");
                after = null;
                return v;
            }
            return DecVal(r, t, limits, 1, ref rowNodes);
        });
        if (before is not null || after is not null) throw Bad("snapshot without a slot");
        return S2hrValue.FromObj(m);
    }

    // ---------------- Container (SPEC 8 & 9) ----------------

    readonly record struct ExtraPlan(long Anchor, byte Class, int J, S2hrValue State);

    static bool TryInt64Lexeme(string s, out long val)
    {
        if (TryCanonUint(s, out ulong u) && u <= (ulong)long.MaxValue)
        {
            val = (long)u;
            return true;
        }
        if (TryCanonNeg(s, out ulong neg))
        {
            if (neg == (ulong)long.MaxValue + 1UL) { val = long.MinValue; return true; }
            if (neg <= (ulong)long.MaxValue) { val = -(long)neg; return true; }
        }
        val = 0;
        return false;
    }

    static List<ExtraPlan> PlanExtras(S2hrValue root, int n)
    {
        long last = (long)n - 1;
        var extras = new List<ExtraPlan>();
        if (root.Get("initial_state") is { IsObj: true } init)
            extras.Add(new(-1, 0, 0, init));
        if (root.Get("floor_digests") is { Kind: S2hrKind.Arr, ArrItems: { } floors })
        {
            for (int j = 0; j < floors.Length; j++)
            {
                var f = floors[j];
                if (f.Get("state") is { IsObj: true } st)
                {
                    long anchor = last;
                    if (f.Get("after_action") is { Kind: S2hrKind.Num, Text: { } lex } &&
                        TryInt64Lexeme(lex, out long parsed) && parsed >= -1 && parsed <= last)
                        anchor = parsed;
                    extras.Add(new(anchor, 1, j, st));
                }
            }
        }
        if (root.Get("result")?.Get("terminal_state") is { IsObj: true } term)
            extras.Add(new(last, 2, 0, term));
        extras.Sort((a, b) =>
        {
            int cmp = a.Anchor.CompareTo(b.Anchor);
            if (cmp != 0) return cmp;
            cmp = a.Class.CompareTo(b.Class);
            return cmp != 0 ? cmp : a.J.CompareTo(b.J);
        });
        return extras;
    }

    static ulong EncExtrasAt(List<ExtraPlan> extras, ref int eIdx, long anchor, Registers reg, StringTab t, List<byte> body)
    {
        ulong items = 0;
        while (eIdx < extras.Count && extras[eIdx].Anchor == anchor)
        {
            body.Add(IExtra);
            EncGsnap(extras[eIdx].State, reg, t, body);
            eIdx++;
            items++;
        }
        return items;
    }

    static void EncHead(S2hrValue root, Dictionary<(byte Class, int J), int> ord, int n, StringTab t, List<byte> outBytes)
    {
        void WriteXref((byte Class, int J) key)
        {
            outBytes.Add(TXref);
            WriteUv(outBytes, (ulong)ord[key]);
        }

        var top = root.ObjMembers!;
        outBytes.Add(TObj);
        WriteUv(outBytes, (ulong)top.Length);
        for (int i = 0; i < top.Length; i++)
        {
            var (k, v) = top[i];
            WriteUv(outBytes, t.Id(k));
            if (string.Equals(k, "actions", StringComparison.Ordinal) && v.Kind == S2hrKind.Arr)
            {
                outBytes.Add(TRows);
                WriteUv(outBytes, (ulong)n);
            }
            else if (string.Equals(k, "initial_state", StringComparison.Ordinal) && v.IsObj)
            {
                WriteXref((0, 0));
            }
            else if (string.Equals(k, "floor_digests", StringComparison.Ordinal) && v.Kind == S2hrKind.Arr)
            {
                var floors = v.ArrItems!;
                outBytes.Add(TArr);
                WriteUv(outBytes, (ulong)floors.Length);
                for (int j = 0; j < floors.Length; j++)
                {
                    var f = floors[j];
                    if (f.ObjMembers is not { } fm)
                    {
                        EncVal(f, t, outBytes);
                        continue;
                    }
                    outBytes.Add(TObj);
                    WriteUv(outBytes, (ulong)fm.Length);
                    for (int m = 0; m < fm.Length; m++)
                    {
                        var (fk, fv) = fm[m];
                        WriteUv(outBytes, t.Id(fk));
                        if (string.Equals(fk, "state", StringComparison.Ordinal) && fv.IsObj) WriteXref((1, j));
                        else EncVal(fv, t, outBytes);
                    }
                }
            }
            else if (string.Equals(k, "result", StringComparison.Ordinal) && v.ObjMembers is { } rm)
            {
                outBytes.Add(TObj);
                WriteUv(outBytes, (ulong)rm.Length);
                for (int m = 0; m < rm.Length; m++)
                {
                    var (rk, rv) = rm[m];
                    WriteUv(outBytes, t.Id(rk));
                    if (string.Equals(rk, "terminal_state", StringComparison.Ordinal) && rv.IsObj) WriteXref((2, 0));
                    else EncVal(rv, t, outBytes);
                }
            }
            else
            {
                EncVal(v, t, outBytes);
            }
        }
    }

    // Streams top-level "actions" row by row so only one row (and the non-actions head/floors) is in memory at once.
    public static byte[] EncodeJson(ReadOnlySpan<byte> v2Json, int k = DefaultK, CancellationToken ct = default)
    {
        try { _ = StrictUtf8.GetCharCount(v2Json); }
        catch (DecoderFallbackException) { throw Bad("json utf-8"); }
        var interner = new Utf8StringInterner();
        var reader = new JsonReader(v2Json, 64, interner);
        reader.SkipWs();
        if (reader.P >= v2Json.Length || v2Json[reader.P] != (byte)'{')
            return Encode(ParseJson(v2Json), k);
        if (k < 1 || k > MaxFormatK) throw Bad("K out of range");

        reader.P++;
        reader.SkipWs();
        var topMembers = new List<(string Name, S2hrValue Val)>();
        var seenTop = new HashSet<string>(StringComparer.Ordinal);
        List<(int Offset, int Length)>? rowSlices = null;
        int actionsMemberIndex = -1;
        if (reader.P < v2Json.Length && v2Json[reader.P] == (byte)'}')
        {
            reader.P++;
        }
        else
        {
            while (true)
            {
                reader.SkipWs();
                if (reader.P >= v2Json.Length || v2Json[reader.P] != (byte)'"')
                    throw Bad($"json member name at {reader.P}");
                string key = reader.ReadString();
                if (!seenTop.Add(key)) throw Bad("json duplicate member");
                reader.SkipWs();
                if (reader.P >= v2Json.Length || v2Json[reader.P] != (byte)':')
                    throw Bad($"json ':' at {reader.P}");
                reader.P++;
                reader.SkipWs();
                if (string.Equals(key, "actions", StringComparison.Ordinal) &&
                    reader.P < v2Json.Length && v2Json[reader.P] == (byte)'[')
                {
                    rowSlices = reader.ScanArrayElementSlices(1);
                    actionsMemberIndex = topMembers.Count;
                    topMembers.Add((key, S2hrValue.FromArr([])));
                }
                else
                {
                    topMembers.Add((key, reader.Value(1)));
                }
                reader.SkipWs();
                if (reader.P >= v2Json.Length) throw Bad($"json object at {reader.P}");
                byte c = v2Json[reader.P++];
                if (c == (byte)'}') break;
                if (c != (byte)',') throw Bad($"json object at {reader.P - 1}");
            }
        }
        reader.SkipWs();
        if (reader.P != v2Json.Length) throw Bad("json trailing bytes");

        var rootHead = S2hrValue.FromObj(topMembers.ToArray());
        if (rowSlices is null)
            return Encode(rootHead, k);

        int n = rowSlices.Count;
        var extras = PlanExtras(rootHead, n);
        var ord = new Dictionary<(byte Class, int J), int>(extras.Count);
        for (int i = 0; i < extras.Count; i++)
            ord[(extras[i].Class, extras[i].J)] = i;

        using var v2HashStream = new HashingStream();
        v2HashStream.WriteByte((byte)'{');
        for (int m = 0; m < actionsMemberIndex; m++)
        {
            if (m > 0) v2HashStream.WriteByte((byte)',');
            WriteCanonicalString(topMembers[m].Name, v2HashStream);
            v2HashStream.WriteByte((byte)':');
            WriteCanonicalV2(topMembers[m].Val, v2HashStream);
        }
        if (actionsMemberIndex > 0) v2HashStream.WriteByte((byte)',');
        WriteCanonicalString("actions", v2HashStream);
        v2HashStream.WriteByte((byte)':');
        v2HashStream.WriteByte((byte)'[');

        var outBytes = new List<byte>(4096);
        outBytes.AddRange(Header);

        int nseg = Math.Max(1, (n + k - 1) / k);
        var index = new (int Len, byte[] Hash)[nseg];
        int eIdx = 0;
        for (int s = 0; s < nseg; s++)
        {
            ct.ThrowIfCancellationRequested();
            int lo = s * k;
            int hi = Math.Min((s + 1) * k, n);
            var t = new StringTab();
            var body = new List<byte>();
            var reg = new Registers();
            ulong items = 0;
            if (s == 0)
                items += EncExtrasAt(extras, ref eIdx, -1, reg, t, body);
            for (int r = lo; r < hi; r++)
            {
                var slice = v2Json.Slice(rowSlices[r].Offset, rowSlices[r].Length);
                var rowReader = new JsonReader(slice, 64, interner);
                var row = rowReader.Value(2);
                EncRow(row, reg, t, body);
                items += 1UL + EncExtrasAt(extras, ref eIdx, r, reg, t, body);
                if (r > 0) v2HashStream.WriteByte((byte)',');
                WriteCanonicalV2(row, v2HashStream);
            }

            var seg = new List<byte>(body.Count + 256);
            WriteUv(seg, (ulong)lo);
            WriteUv(seg, items);
            t.WriteTo(seg);
            seg.AddRange(body);
            byte[] segBytes = seg.ToArray();
            index[s] = (segBytes.Length, SHA256.HashData(segBytes));
            outBytes.AddRange(segBytes);
        }

        v2HashStream.WriteByte((byte)']');
        for (int m = actionsMemberIndex + 1; m < topMembers.Count; m++)
        {
            v2HashStream.WriteByte((byte)',');
            WriteCanonicalString(topMembers[m].Name, v2HashStream);
            v2HashStream.WriteByte((byte)':');
            WriteCanonicalV2(topMembers[m].Val, v2HashStream);
        }
        v2HashStream.WriteByte((byte)'}');
        var (canonV2Bytes, canonV2Sha) = v2HashStream.Finish();

        var tr = new List<byte>(1024);
        WriteUv(tr, (ulong)k);
        WriteUv(tr, (ulong)n);
        WriteUv(tr, (ulong)extras.Count);
        WriteUv(tr, (ulong)nseg);
        for (int s = 0; s < nseg; s++)
        {
            WriteUv(tr, (ulong)index[s].Len);
            tr.AddRange(index[s].Hash);
        }

        WriteUv(tr, canonV2Bytes);
        tr.AddRange(canonV2Sha);

        var headTab = new StringTab();
        var headBody = new List<byte>();
        EncHead(rootHead, ord, n, headTab, headBody);
        headTab.WriteTo(tr);
        tr.AddRange(headBody);

        byte[] trBytes = tr.ToArray();
        outBytes.AddRange(trBytes);

        byte[] trailerSha;
        using (var hash = IncrementalHash.CreateHash(HashAlgorithmName.SHA256))
        {
            hash.AppendData(Header);
            hash.AppendData(trBytes);
            trailerSha = hash.GetHashAndReset();
        }
        outBytes.AddRange(trailerSha);
        Span<byte> tlBuf = stackalloc byte[4];
        BinaryPrimitives.WriteUInt32LittleEndian(tlBuf, checked((uint)trBytes.Length));
        outBytes.Add(tlBuf[0]);
        outBytes.Add(tlBuf[1]);
        outBytes.Add(tlBuf[2]);
        outBytes.Add(tlBuf[3]);
        outBytes.AddRange(EndMagic);

        return outBytes.ToArray();
    }

    public static byte[] Encode(S2hrValue root, int k = DefaultK)
    {
        if (!root.IsObj) throw Bad("the document is not an object");
        if (k < 1 || k > MaxFormatK) throw Bad("K out of range");
        if (root.Get("actions") is not { Kind: S2hrKind.Arr, ArrItems: { } rows })
            throw Bad("the document has no actions array");

        int n = rows.Length;
        var extras = PlanExtras(root, n);
        var ord = new Dictionary<(byte Class, int J), int>(extras.Count);
        for (int i = 0; i < extras.Count; i++)
            ord[(extras[i].Class, extras[i].J)] = i;

        var outBytes = new List<byte>(4096);
        outBytes.AddRange(Header);

        int nseg = Math.Max(1, (n + k - 1) / k);
        var index = new (int Len, byte[] Hash)[nseg];
        int eIdx = 0;
        for (int s = 0; s < nseg; s++)
        {
            int lo = s * k;
            int hi = Math.Min((s + 1) * k, n);
            var t = new StringTab();
            var body = new List<byte>();
            var reg = new Registers();
            ulong items = 0;
            if (s == 0)
                items += EncExtrasAt(extras, ref eIdx, -1, reg, t, body);
            for (int r = lo; r < hi; r++)
            {
                EncRow(rows[r], reg, t, body);
                items += 1UL + EncExtrasAt(extras, ref eIdx, r, reg, t, body);
            }

            var seg = new List<byte>(body.Count + 256);
            WriteUv(seg, (ulong)lo);
            WriteUv(seg, items);
            t.WriteTo(seg);
            seg.AddRange(body);
            byte[] segBytes = seg.ToArray();
            index[s] = (segBytes.Length, SHA256.HashData(segBytes));
            outBytes.AddRange(segBytes);
        }

        var tr = new List<byte>(1024);
        WriteUv(tr, (ulong)k);
        WriteUv(tr, (ulong)n);
        WriteUv(tr, (ulong)extras.Count);
        WriteUv(tr, (ulong)nseg);
        for (int s = 0; s < nseg; s++)
        {
            WriteUv(tr, (ulong)index[s].Len);
            tr.AddRange(index[s].Hash);
        }

        using (var v2Hash = new HashingStream())
        {
            WriteCanonicalV2(root, v2Hash);
            var (v2Len, v2Sha) = v2Hash.Finish();
            WriteUv(tr, v2Len);
            tr.AddRange(v2Sha);
        }

        var headTab = new StringTab();
        var headBody = new List<byte>();
        EncHead(root, ord, n, headTab, headBody);
        headTab.WriteTo(tr);
        tr.AddRange(headBody);

        byte[] trBytes = tr.ToArray();
        outBytes.AddRange(trBytes);

        byte[] trailerSha;
        using (var hash = IncrementalHash.CreateHash(HashAlgorithmName.SHA256))
        {
            hash.AppendData(Header);
            hash.AppendData(trBytes);
            trailerSha = hash.GetHashAndReset();
        }
        outBytes.AddRange(trailerSha);
        Span<byte> tlBuf = stackalloc byte[4];
        BinaryPrimitives.WriteUInt32LittleEndian(tlBuf, checked((uint)trBytes.Length));
        outBytes.Add(tlBuf[0]);
        outBytes.Add(tlBuf[1]);
        outBytes.Add(tlBuf[2]);
        outBytes.Add(tlBuf[3]);
        outBytes.AddRange(EndMagic);

        return outBytes.ToArray();
    }

    public static S2hrFile Open(byte[] b, S2hrLimits? limits = null)
    {
        limits ??= S2hrLimits.Format;
        if (b.Length > limits.MaxContainerBytes) throw Bad("container size limit");
        if (b.Length < Header.Length + FooterLength ||
            !b.AsSpan(0, Header.Length).SequenceEqual(Header) ||
            !b.AsSpan(b.Length - EndMagic.Length, EndMagic.Length).SequenceEqual(EndMagic))
            throw Bad("not an S2HR version 3 file");

        int foot = b.Length - FooterLength;
        uint tl = BinaryPrimitives.ReadUInt32LittleEndian(b.AsSpan(foot + 32, 4));
        if (tl > (uint)(foot - Header.Length)) throw Bad("trailer length");
        int trailerOff = foot - (int)tl;

        byte[] trailerSha;
        using (var hash = IncrementalHash.CreateHash(HashAlgorithmName.SHA256))
        {
            hash.AppendData(Header);
            hash.AppendData(b.AsSpan(trailerOff, (int)tl));
            trailerSha = hash.GetHashAndReset();
        }
        if (!trailerSha.AsSpan().SequenceEqual(b.AsSpan(foot, 32)))
            throw Bad("trailer hash");

        var r = new BinReader(b, trailerOff, (int)tl);
        ulong k = r.Uv(), n = r.Uv(), nExtras = r.Uv();
        int ns = r.Count();
        if (k == 0 || k > (ulong)limits.MaxK || k > MaxFormatK ||
            n > uint.MaxValue || n > (ulong)limits.MaxRows ||
            nExtras > uint.MaxValue || nExtras > (ulong)limits.MaxExtras)
            throw Bad("trailer counts");

        int ki = (int)k, ni = (int)n;
        int expectedSegs = Math.Max(1, (ni + ki - 1) / ki);
        if (ns != expectedSegs) throw Bad("segment count");

        int off = Header.Length;
        var index = new S2hrSegmentEntry[ns];
        for (int s = 0; s < ns; s++)
        {
            ulong len = r.Uv();
            if (len > (ulong)(trailerOff - off)) throw Bad("segment length");
            int leni = (int)len;
            index[s] = new S2hrSegmentEntry(off, leni, r.Hash());
            off += leni;
        }
        if (off != trailerOff) throw Bad("the index does not cover the segments");

        ulong v2Bytes = r.Uv();
        if (v2Bytes > limits.MaxV2Bytes) throw Bad("v2_bytes limit");
        byte[] v2Sha = r.Hash();
        return new S2hrFile(b, ki, ni, (int)nExtras, index, v2Bytes, v2Sha, trailerSha, trailerOff, r.P, foot - r.P);
    }

    public static (S2hrValue[] Rows, S2hrValue[] Extras) DecodeSegment(S2hrFile f, int s, int? upto = null, S2hrLimits? limits = null)
    {
        limits ??= S2hrLimits.Format;
        if (s < 0 || s >= f.Index.Count) throw Bad("segment number");
        var entry = f.Index[s];
        var segSpan = f.Buffer.AsSpan(entry.Offset, entry.Length);
        if (!SHA256.HashData(segSpan).AsSpan().SequenceEqual(entry.Sha256))
            throw Bad($"segment {s} hash");

        var r = new BinReader(f.Buffer, entry.Offset, entry.Length);
        if (r.Uv() != (ulong)((long)s * f.K)) throw Bad("segment first row");
        int items = r.Count();
        var t = ReadTable(r, limits);
        int startRow = Math.Min(s * f.K, f.RowCount);
        int want = Math.Min(f.K, f.RowCount - startRow);

        var reg = new Registers();
        var rows = new List<S2hrValue>(want);
        var extras = new List<S2hrValue>();
        for (int i = 0; i < items; i++)
        {
            byte tag = r.U8();
            if (tag == IRow)
            {
                if (rows.Count == want) throw Bad("segment row count");
                rows.Add(DecRow(reg, r, t, limits));
                if (upto == rows.Count - 1)
                    return (rows.ToArray(), extras.ToArray());
            }
            else if (tag == IExtra)
            {
                if (s > 0 && rows.Count == 0) throw Bad("extra snapshot before the first row of a segment");
                extras.Add(DecGsnap(reg, r, t, limits));
            }
            else throw Bad($"item tag 0x{tag:x2}");
        }
        if (rows.Count != want || r.Remaining != 0) throw Bad("segment contents");
        return (rows.ToArray(), extras.ToArray());
    }

    public static S2hrValue DecodeRow(S2hrFile f, int rowIndex, S2hrLimits? limits = null)
    {
        if (rowIndex < 0 || rowIndex >= f.RowCount) throw Bad("row number");
        int s = rowIndex / f.K;
        var (rows, _) = DecodeSegment(f, s, rowIndex - s * f.K, limits);
        return rows[^1];
    }

    internal static S2hrValue DecodeHead(S2hrFile f, S2hrValue[]? rows, S2hrValue[]? extras, bool light, S2hrLimits limits)
    {
        if (!light && (rows is null || extras is null || extras.Length != f.ExtraCount))
            throw Bad("extra snapshot count");

        bool rowsUsed = false;
        var extraUsed = new bool[f.ExtraCount];
        var r = new BinReader(f.Buffer, f.HeadOffset, f.HeadLength);
        var t = ReadTable(r, limits);
        int headNodes = 0;

        S2hrValue Go(int depth)
        {
            if (depth > limits.MaxDepth) throw Bad("nesting depth");
            byte tag = r.Peek();
            if (tag == TRows)
            {
                r.P++;
                if (r.Uv() != (ulong)f.RowCount || rowsUsed) throw Bad("head row count");
                rowsUsed = true;
                return S2hrValue.FromArr(light ? [] : rows!);
            }
            if (tag == TXref)
            {
                r.P++;
                ulong ord = r.Uv();
                if (ord >= (ulong)f.ExtraCount || extraUsed[(int)ord]) throw Bad("extra reference");
                extraUsed[(int)ord] = true;
                return light ? S2hrValue.Null : extras![(int)ord];
            }
            if (tag == TArr)
            {
                r.P++;
                int n = r.Count(limits.MaxArrayElements);
                var a = new S2hrValue[n];
                for (int i = 0; i < n; i++) a[i] = Go(depth + 1);
                return S2hrValue.FromArr(a);
            }
            if (tag == TObj)
            {
                r.P++;
                return S2hrValue.FromObj(DecMembers(r, t, limits, _ => Go(depth + 1)));
            }
            return DecVal(r, t, limits, depth, ref headNodes);
        }

        var doc = Go(0);
        if (r.Remaining != 0 || !doc.IsObj || !rowsUsed || (!light && extraUsed.Any(u => !u)))
            throw Bad("head");
        return doc;
    }

    public static S2hrValue Decode(byte[] b, out S2hrFile file, S2hrLimits? limits = null)
    {
        limits ??= S2hrLimits.Format;
        file = Open(b, limits);
        var rows = new List<S2hrValue>(file.RowCount);
        var extras = new List<S2hrValue>(file.ExtraCount);
        for (int s = 0; s < file.Index.Count; s++)
        {
            var (segRows, segExtras) = DecodeSegment(file, s, null, limits);
            rows.AddRange(segRows);
            extras.AddRange(segExtras);
        }
        var doc = DecodeHead(file, rows.ToArray(), extras.ToArray(), light: false, limits);
        byte[] v2 = ToV2Bytes(doc);
        if ((ulong)v2.Length != file.V2Bytes || !SHA256.HashData(v2).AsSpan().SequenceEqual(file.V2Sha256))
            throw Bad("v2 hash");
        return doc;
    }

    // Verifies the container by decoding every segment, extra snapshot, and head node into an incremental
    // SHA-256 + byte-length stream (holding at most one decoded segment in memory, never a second 23 MiB array).
    public static void VerifyDecodeToV2(byte[] b, out S2hrFile file, out ulong decodedV2Bytes, out byte[] decodedV2Sha256,
        S2hrLimits? limits = null, CancellationToken ct = default)
    {
        limits ??= S2hrLimits.Format;
        var f = Open(b, limits);
        file = f;

        var rowsPlaceholder = S2hrValue.FromStr("__s2hr_rows__");
        var xrefMap = new Dictionary<S2hrValue, int>(f.ExtraCount, ReferenceEqualityComparer.Instance);
        bool rowsSeen = false, xrefBeforeRows = false;
        var extraUsed = new bool[f.ExtraCount];
        var r = new BinReader(f.Buffer, f.HeadOffset, f.HeadLength);
        var t = ReadTable(r, limits);
        int headNodes = 0;

        S2hrValue ReadHeadTree(int depth)
        {
            if (depth > limits.MaxDepth) throw Bad("nesting depth");
            byte tag = r.Peek();
            if (tag == TRows)
            {
                r.P++;
                if (r.Uv() != (ulong)f.RowCount || rowsSeen) throw Bad("head row count");
                rowsSeen = true;
                return rowsPlaceholder;
            }
            if (tag == TXref)
            {
                r.P++;
                ulong ord = r.Uv();
                if (ord >= (ulong)f.ExtraCount || extraUsed[(int)ord]) throw Bad("extra reference");
                extraUsed[(int)ord] = true;
                if (!rowsSeen) xrefBeforeRows = true;
                var placeholder = S2hrValue.FromStr("__s2hr_xref__");
                xrefMap[placeholder] = (int)ord;
                return placeholder;
            }
            if (tag == TArr)
            {
                r.P++;
                int count = r.Count(limits.MaxArrayElements);
                var a = new S2hrValue[count];
                for (int i = 0; i < count; i++) a[i] = ReadHeadTree(depth + 1);
                return S2hrValue.FromArr(a);
            }
            if (tag == TObj)
            {
                r.P++;
                return S2hrValue.FromObj(DecMembers(r, t, limits, _ => ReadHeadTree(depth + 1)));
            }
            return DecVal(r, t, limits, depth, ref headNodes);
        }

        var headDoc = ReadHeadTree(0);
        if (r.Remaining != 0 || !headDoc.IsObj || !rowsSeen || extraUsed.Any(u => !u))
            throw Bad("head");

        var extras = new List<S2hrValue>(f.ExtraCount);
        if (xrefBeforeRows)
        {
            for (int s = 0; s < f.Index.Count; s++)
            {
                ct.ThrowIfCancellationRequested();
                var (_, segExtras) = DecodeSegment(f, s, null, limits);
                extras.AddRange(segExtras);
            }
            if (extras.Count != f.ExtraCount) throw Bad("extra snapshot count");
        }

        using var hashStream = new HashingStream();
        void WriteStreaming(S2hrValue v)
        {
            if (ReferenceEquals(v, rowsPlaceholder))
            {
                hashStream.WriteByte((byte)'[');
                int writtenRows = 0;
                for (int s = 0; s < f.Index.Count; s++)
                {
                    ct.ThrowIfCancellationRequested();
                    var (segRows, segExtras) = DecodeSegment(f, s, null, limits);
                    if (!xrefBeforeRows) extras.AddRange(segExtras);
                    for (int i = 0; i < segRows.Length; i++)
                    {
                        if (writtenRows++ > 0) hashStream.WriteByte((byte)',');
                        WriteCanonicalV2(segRows[i], hashStream);
                    }
                }
                if (writtenRows != f.RowCount || extras.Count != f.ExtraCount)
                    throw Bad("extra snapshot count");
                hashStream.WriteByte((byte)']');
                return;
            }
            if (xrefMap.TryGetValue(v, out int ord))
            {
                WriteCanonicalV2(extras[ord], hashStream);
                return;
            }
            switch (v.Kind)
            {
                case S2hrKind.Arr:
                {
                    hashStream.WriteByte((byte)'[');
                    var a = v.ArrItems!;
                    for (int i = 0; i < a.Length; i++)
                    {
                        if (i > 0) hashStream.WriteByte((byte)',');
                        WriteStreaming(a[i]);
                    }
                    hashStream.WriteByte((byte)']');
                    break;
                }
                case S2hrKind.Obj:
                {
                    hashStream.WriteByte((byte)'{');
                    var m = v.ObjMembers!;
                    for (int i = 0; i < m.Length; i++)
                    {
                        if (i > 0) hashStream.WriteByte((byte)',');
                        WriteCanonicalString(m[i].Name, hashStream);
                        hashStream.WriteByte((byte)':');
                        WriteStreaming(m[i].Val);
                    }
                    hashStream.WriteByte((byte)'}');
                    break;
                }
                default:
                    WriteCanonicalV2(v, hashStream);
                    break;
            }
        }

        WriteStreaming(headDoc);
        (decodedV2Bytes, decodedV2Sha256) = hashStream.Finish();
        if (decodedV2Bytes != f.V2Bytes || !decodedV2Sha256.AsSpan().SequenceEqual(f.V2Sha256))
            throw Bad("v2 hash");
    }

    public static byte[] DecodeToV2(byte[] b, S2hrLimits? limits = null) =>
        DecodeToV2(b, out _, limits);

    public static byte[] DecodeToV2(byte[] b, out S2hrFile file, S2hrLimits? limits = null)
    {
        limits ??= S2hrLimits.Format;
        file = Open(b, limits);
        var rows = new List<S2hrValue>(file.RowCount);
        var extras = new List<S2hrValue>(file.ExtraCount);
        for (int s = 0; s < file.Index.Count; s++)
        {
            var (segRows, segExtras) = DecodeSegment(file, s, null, limits);
            rows.AddRange(segRows);
            extras.AddRange(segExtras);
        }
        var doc = DecodeHead(file, rows.ToArray(), extras.ToArray(), light: false, limits);
        byte[] v2 = ToV2Bytes(doc);
        if ((ulong)v2.Length != file.V2Bytes || !SHA256.HashData(v2).AsSpan().SequenceEqual(file.V2Sha256))
            throw Bad("v2 hash");
        return v2;
    }

    sealed class OrdinalSortedDictionaryConverter<TValue> : JsonConverter<SortedDictionary<string, TValue>>
    {
        public override SortedDictionary<string, TValue>? Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options)
        {
            if (reader.TokenType == JsonTokenType.Null) return null;
            if (reader.TokenType != JsonTokenType.StartObject) throw new JsonException();
            var dict = new SortedDictionary<string, TValue>(StringComparer.Ordinal);
            var valConverter = (JsonConverter<TValue>)options.GetConverter(typeof(TValue));
            while (reader.Read())
            {
                if (reader.TokenType == JsonTokenType.EndObject) return dict;
                if (reader.TokenType != JsonTokenType.PropertyName) throw new JsonException();
                string key = reader.GetString()!;
                if (!reader.Read()) throw new JsonException();
                TValue val = reader.TokenType == JsonTokenType.Null
                    ? default!
                    : valConverter.Read(ref reader, typeof(TValue), options)!;
                dict[key] = val;
            }
            throw new JsonException();
        }

        public override void Write(Utf8JsonWriter writer, SortedDictionary<string, TValue> value, JsonSerializerOptions options)
        {
            writer.WriteStartObject();
            var valConverter = (JsonConverter<TValue>)options.GetConverter(typeof(TValue));
            foreach (var kv in value)
            {
                writer.WritePropertyName(kv.Key);
                if (kv.Value is null) writer.WriteNullValue();
                else valConverter.Write(writer, kv.Value, options);
            }
            writer.WriteEndObject();
        }
    }

    // Validates every element against `elementOptions` and discards it immediately so only one row is live at once.
    sealed class ValidatingDiscardingArrayConverter<T>(JsonSerializerOptions elementOptions) : JsonConverter<T[]>
    {
        [ThreadStatic] public static CancellationToken CurrentToken;

        public override T[]? Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options)
        {
            if (reader.TokenType == JsonTokenType.Null) return null;
            if (reader.TokenType != JsonTokenType.StartArray) throw new JsonException();
            int index = 0;
            while (reader.Read())
            {
                if (reader.TokenType == JsonTokenType.EndArray) return [];
                if ((index++ & 15) == 0) CurrentToken.ThrowIfCancellationRequested();
                var item = JsonSerializer.Deserialize<T>(ref reader, elementOptions);
                if (item is null) throw new JsonException();
            }
            throw new JsonException();
        }

        public override void Write(Utf8JsonWriter writer, T[] value, JsonSerializerOptions options) =>
            throw new NotSupportedException();
    }

    // Scoped to typed payload deserialization/round-trip so RecordingFormat.Json stays completely untouched.
    internal static readonly JsonSerializerOptions PayloadJson = new()
    {
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
        Converters =
        {
            new OrdinalSortedDictionaryConverter<decimal>(),
            new OrdinalSortedDictionaryConverter<RngCheckpoint>(),
            new OrdinalSortedDictionaryConverter<string[]>(),
        }
    };

    internal static readonly JsonSerializerOptions StrictPayloadJson = new()
    {
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
        UnmappedMemberHandling = JsonUnmappedMemberHandling.Disallow,
        Converters =
        {
            new OrdinalSortedDictionaryConverter<decimal>(),
            new OrdinalSortedDictionaryConverter<RngCheckpoint>(),
            new OrdinalSortedDictionaryConverter<string[]>(),
        }
    };

    static readonly JsonSerializerOptions StrictHeadPayloadJson = new()
    {
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
        UnmappedMemberHandling = JsonUnmappedMemberHandling.Disallow,
        Converters =
        {
            new ValidatingDiscardingArrayConverter<ActionRow>(StrictPayloadJson),
            new ValidatingDiscardingArrayConverter<FloorDigest>(StrictPayloadJson),
            new OrdinalSortedDictionaryConverter<decimal>(),
            new OrdinalSortedDictionaryConverter<RngCheckpoint>(),
            new OrdinalSortedDictionaryConverter<string[]>(),
        }
    };

    static readonly JsonSerializerOptions LenientHeadPayloadJson = new()
    {
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
        Converters =
        {
            new ValidatingDiscardingArrayConverter<ActionRow>(RecordingFormat.Json),
            new ValidatingDiscardingArrayConverter<FloorDigest>(RecordingFormat.Json),
        }
    };

    static bool HasUniqueTopLevelMembers(ReadOnlySpan<byte> utf8Json)
    {
        var reader = new Utf8JsonReader(utf8Json, isFinalBlock: true, default);
        var seen = new HashSet<string>(StringComparer.Ordinal);
        while (reader.Read())
        {
            if (reader.CurrentDepth == 1 && reader.TokenType == JsonTokenType.PropertyName &&
                !seen.Add(reader.GetString()!))
                return false;
        }
        return true;
    }

    // Validates the full payload (each ActionRow and FloorDigest one at a time, retaining none) and returns the head.
    internal static (bool Strict, RunPayload Head) ParseUploadHead(ReadOnlySpan<byte> utf8Json, CancellationToken ct)
    {
        ValidatingDiscardingArrayConverter<ActionRow>.CurrentToken = ct;
        ValidatingDiscardingArrayConverter<FloorDigest>.CurrentToken = ct;
        try
        {
            try
            {
                if (HasUniqueTopLevelMembers(utf8Json))
                {
                    var exact = JsonSerializer.Deserialize<RunPayload>(utf8Json, StrictHeadPayloadJson);
                    if (exact is not null) return (true, exact);
                }
            }
            catch (JsonException) { }
            ct.ThrowIfCancellationRequested();
            var lenient = JsonSerializer.Deserialize<RunPayload>(utf8Json, LenientHeadPayloadJson)!;
            return (false, lenient);
        }
        finally
        {
            ValidatingDiscardingArrayConverter<ActionRow>.CurrentToken = default;
            ValidatingDiscardingArrayConverter<FloorDigest>.CurrentToken = default;
        }
    }
}
#endif
