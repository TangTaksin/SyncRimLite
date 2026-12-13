using SyncRimLite.Models;

namespace SyncRimLite.Hardware;

public sealed class SyncLightProtocol
{
    private int _seq = 1;

    public const int MaxSyncScreenPacketLength = 7 + 255 * 5;

    public const byte CmdSetSyncScreen = 0x80;    // 128
    public const byte CmdWriteDeviceInfo = 0x81;  // 129
    public const byte CmdReadDeviceInfo = 0x82;   // 130
    public const byte CmdReadDeviceUuid = 0x83;   // 131
    public const byte CmdSetLedEffect = 0x85;     // 133
    public const byte CmdSetSectionLed = 0x86;    // 134
    public const byte CmdSetBrightness = 0x87;    // 135
    public const byte CmdSetAutoOff = 0x89;       // 137
    public const byte CmdSetDynamicSpeed = 0x8A;  // 138
    public const byte CmdSetSoundSens = 0x8B;     // 139
    public const byte CmdSetExternalAudio = 0x91; // 145
    public const byte CmdSetOpenUrl = 0x93;       // 147
    public const byte CmdSetLampsAmount = 0x95;   // 149
    public const byte CmdSetWhiteBright = 0x96;   // 150
    public const byte CmdTurnOffLight = 0x97;     // 151
    public const byte CmdComputerRhythm = 0x98;   // 152

    private byte NextSeq()
    {
        int s = Interlocked.Increment(ref _seq);
        int wrapped = ((s - 1) % 254) + 1;
        return (byte)wrapped;
    }

    private static byte ComputeChecksum(ReadOnlySpan<byte> packetWithoutChecksum)
    {
        int sum = 0;
        for (int i = 0; i < packetWithoutChecksum.Length; i++)
            sum += packetWithoutChecksum[i];
        return (byte)(sum & 0xFF);
    }

    private byte[] BuildRbPacket(byte cmd, ReadOnlySpan<byte> payload)
    {
        int len = 6 + payload.Length;
        byte[] buf = new byte[len];
        buf[0] = (byte)'R';
        buf[1] = (byte)'B';
        buf[2] = (byte)len;
        buf[3] = NextSeq();
        buf[4] = cmd;
        payload.CopyTo(buf.AsSpan(5));
        buf[len - 1] = ComputeChecksum(buf.AsSpan(0, len - 1));
        return buf;
    }

    public byte[] BuildReadDeviceInfo() => BuildRbPacket(CmdReadDeviceInfo, ReadOnlySpan<byte>.Empty);

    public byte[] BuildSetOpenUrl(bool enable) => BuildRbPacket(CmdSetOpenUrl, new byte[] { enable ? (byte)1 : (byte)0 });

    public byte[] BuildTurnOffLight() => BuildRbPacket(CmdTurnOffLight, ReadOnlySpan<byte>.Empty);

    public byte[] BuildSetBrightness(byte brightness) => BuildRbPacket(CmdSetBrightness, new[] { brightness });

    public byte[] BuildSetLedEffect(byte effectType, byte effectIndex) =>
        BuildRbPacket(CmdSetLedEffect, new[] { effectType, effectIndex });

    public byte[] BuildSetLampsAmount(byte count) => BuildRbPacket(CmdSetLampsAmount, new[] { count });

    public byte[] BuildSolidColorSection(RgbColor color, int lampsAmount)
    {
        int count = Math.Clamp(lampsAmount, 1, 254);
        if (count < 254)
        {
            byte[] segs =
            [
                1, color.R, color.G, color.B, (byte)count,
                (byte)(count + 1), 0, 0, 0, 254
            ];
            return BuildRbPacket(CmdSetSectionLed, segs);
        }
        else
        {
            byte[] segs = [1, color.R, color.G, color.B, 254];
            return BuildRbPacket(CmdSetSectionLed, segs);
        }
    }

    /// <summary>
    /// Builds an SC (0x80) multi-segment frame with Run-Length Encoding so adjacent identical LEDs
    /// merge into a single 5-byte segment [start, R, G, B, end], minimizing USB HID traffic.
    /// </summary>
    public byte[] BuildSyncScreenFrame(ReadOnlySpan<RgbColor> leds, bool clearUnusedTail = false)
    {
        Span<byte> tmp = stackalloc byte[MaxSyncScreenPacketLength];
        int len = WriteSyncScreenFrame(leds, clearUnusedTail, tmp);
        return tmp[..len].ToArray();
    }

    /// <summary>
    /// Zero-allocation variant of <see cref="BuildSyncScreenFrame"/>: writes the packet into
    /// <paramref name="destination"/> and returns the number of bytes written.
    /// </summary>
    public int WriteSyncScreenFrame(ReadOnlySpan<RgbColor> leds, bool clearUnusedTail, Span<byte> destination)
    {
        int count = Math.Min(leds.Length, 254);
        if (count == 0)
        {
            if (destination.Length < 6) throw new ArgumentException("Destination too small", nameof(destination));
            destination[0] = (byte)'R';
            destination[1] = (byte)'B';
            destination[2] = 6;
            destination[3] = NextSeq();
            destination[4] = CmdTurnOffLight;
            destination[5] = ComputeChecksum(destination[..5]);
            return 6;
        }

        bool addTail = clearUnusedTail && count < 254;
        int maxLen = 7 + (count + (addTail ? 1 : 0)) * 5;
        if (destination.Length < maxLen) throw new ArgumentException("Destination too small", nameof(destination));

        int segPos = 0;
        int i = 0;
        while (i < count)
        {
            RgbColor c = leds[i];
            int start = i + 1; // 1-indexed
            int end = start;
            while (i + 1 < count && leds[i + 1] == c)
            {
                i++;
                end = i + 1;
            }

            destination[6 + segPos++] = (byte)start;
            destination[6 + segPos++] = c.R;
            destination[6 + segPos++] = c.G;
            destination[6 + segPos++] = c.B;
            destination[6 + segPos++] = (byte)end;
            i++;
        }

        if (addTail)
        {
            destination[6 + segPos++] = (byte)(count + 1);
            destination[6 + segPos++] = 0;
            destination[6 + segPos++] = 0;
            destination[6 + segPos++] = 0;
            destination[6 + segPos++] = 254;
        }

        int totalLen = 7 + segPos;
        destination[0] = (byte)'S';
        destination[1] = (byte)'C';
        destination[2] = (byte)((totalLen >> 8) & 0xFF);
        destination[3] = (byte)(totalLen & 0xFF);
        destination[4] = NextSeq();
        destination[5] = CmdSetSyncScreen;
        destination[totalLen - 1] = ComputeChecksum(destination[..(totalLen - 1)]);
        return totalLen;
    }
}
