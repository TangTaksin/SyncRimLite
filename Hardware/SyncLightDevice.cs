using System.Collections.Concurrent;
using Microsoft.Win32.SafeHandles;
using SyncRimLite.Models;

namespace SyncRimLite.Hardware;

public sealed record DeviceInfo(string ProductIdHex, string UuidHex, string FirmwareVersion, int DisplaySize, int LampsAmount);

public sealed class SyncLightDevice : IDisposable
{
    private readonly SyncLightProtocol _protocol = new();
    private readonly SemaphoreSlim _writeLock = new(1, 1);
    private readonly ConcurrentDictionary<byte, TaskCompletionSource<byte[]>> _pendingReplies = new();

    private SafeFileHandle? _handle;
    private FileStream? _stream;
    private CancellationTokenSource? _readCts;
    private Task? _readTask;

    private int _outputReportLength = 65;
    private int _inputReportLength = 65;
    private byte[] _chunkBuf = new byte[65];
    private readonly byte[] _framePacketBuf = new byte[SyncLightProtocol.MaxSyncScreenPacketLength];

    public bool IsConnected => _stream != null && _handle is { IsInvalid: false, IsClosed: false };
    public string? DevicePath { get; private set; }
    public DeviceInfo? Info { get; private set; }

    public event Action<bool>? ConnectionChanged;
    public event Action<bool>? HardwareSyncButtonPressed;

    public async Task<bool> TryConnectAsync(CancellationToken ct = default)
    {
        if (IsConnected) return true;

        var candidates = Win32Hid.EnumerateSyncLightDevices();
        if (candidates.Count == 0) return false;

        foreach (var cand in candidates)
        {
            SafeFileHandle handle = Win32Hid.OpenDeviceOverlapped(cand.DevicePath);
            if (handle.IsInvalid)
            {
                handle.Dispose();
                continue;
            }

            try
            {
                _handle = handle;
                _outputReportLength = cand.OutputReportLength;
                _inputReportLength = cand.InputReportLength;
                _chunkBuf = new byte[_outputReportLength];
                DevicePath = cand.DevicePath;
                _stream = new FileStream(handle, FileAccess.ReadWrite, 0, isAsync: true);

                _readCts = new CancellationTokenSource();
                _readTask = Task.Run(() => ReadLoopAsync(_readCts.Token));

                // Query device info
                Info = await QueryDeviceInfoAsync(ct);

                // Disable "auto open URL on boot" keyboard simulation (same as official app)
                await SendRawAsync(_protocol.BuildSetOpenUrl(false), ct);

                ConnectionChanged?.Invoke(true);
                return true;
            }
            catch
            {
                Disconnect();
            }
        }

        return false;
    }

    public void Disconnect()
    {
        bool wasConnected = IsConnected;

        try { _readCts?.Cancel(); } catch { }
        try { _stream?.Dispose(); } catch { }
        try { _handle?.Dispose(); } catch { }

        _stream = null;
        _handle = null;
        _readCts?.Dispose();
        _readCts = null;
        DevicePath = null;
        Info = null;

        foreach (var kv in _pendingReplies)
        {
            if (_pendingReplies.TryRemove(kv.Key, out var tcs))
                tcs.TrySetCanceled();
        }

        if (wasConnected)
            ConnectionChanged?.Invoke(false);
    }

    private async Task ReadLoopAsync(CancellationToken ct)
    {
        byte[] buf = new byte[_inputReportLength];
        while (!ct.IsCancellationRequested && _stream != null)
        {
            try
            {
                int read = await _stream.ReadAsync(buf.AsMemory(0, buf.Length), ct);
                if (read <= 1) continue;

                // Strip Windows HID Report ID byte (0x00)
                int offset = buf[0] == 0 ? 1 : 0;
                int payloadLen = read - offset;
                if (payloadLen < 6) continue;

                byte b0 = buf[offset];
                byte b1 = buf[offset + 1];
                bool isRb = b0 == (byte)'R' && b1 == (byte)'B';
                bool isSc = b0 == (byte)'S' && b1 == (byte)'C';
                if (!isRb && !isSc) continue;

                // Hardware controller button event (0xF1 = 241)
                if (isRb && buf[offset + 4] == 241 && payloadLen > 6)
                {
                    HardwareSyncButtonPressed?.Invoke(buf[offset + 6] != 0);
                }

                byte seq = buf[offset + 3];
                if (_pendingReplies.TryRemove(seq, out var tcs))
                {
                    byte[] payload = new byte[payloadLen];
                    Buffer.BlockCopy(buf, offset, payload, 0, payloadLen);
                    tcs.TrySetResult(payload);
                }
            }
            catch (OperationCanceledException)
            {
                break;
            }
            catch
            {
                Disconnect();
                break;
            }
        }
    }

    private async Task<DeviceInfo?> QueryDeviceInfoAsync(CancellationToken ct)
    {
        byte[] req = _protocol.BuildReadDeviceInfo();
        byte[]? resp = await SendAndWaitReplyAsync(req, TimeSpan.FromMilliseconds(350), ct);
        if (resp == null || resp.Length < 24) return null;

        string idHex = Convert.ToHexString(resp.AsSpan(5, 3)).ToLowerInvariant();
        int displaySize = resp[8];
        int lampsAmount = resp[11];
        string uuidHex = Convert.ToHexString(resp.AsSpan(12, 8)).ToLowerInvariant();
        string fw = $"{resp[21]}.{resp[22]}.{resp[23]}";
        return new DeviceInfo(idHex, uuidHex, fw, displaySize, lampsAmount);
    }

    private async Task<byte[]?> SendAndWaitReplyAsync(byte[] packet, TimeSpan timeout, CancellationToken ct)
    {
        if (!IsConnected || packet.Length < 5) return null;

        byte seq = packet[3];
        var tcs = new TaskCompletionSource<byte[]>(TaskCreationOptions.RunContinuationsAsynchronously);
        _pendingReplies[seq] = tcs;

        try
        {
            await SendRawAsync(packet, ct);
            using var timeoutCts = CancellationTokenSource.CreateLinkedTokenSource(ct);
            timeoutCts.CancelAfter(timeout);
            using var reg = timeoutCts.Token.Register(() => tcs.TrySetCanceled());
            return await tcs.Task;
        }
        catch
        {
            _pendingReplies.TryRemove(seq, out _);
            return null;
        }
    }

    // Must be called while holding _writeLock and with _stream != null.
    private async Task WritePacketLockedAsync(ReadOnlyMemory<byte> packet, CancellationToken ct)
    {
        int maxPayloadPerReport = Math.Min(64, _outputReportLength - 1);
        int offset = 0;

        while (offset < packet.Length)
        {
            int chunkLen = Math.Min(maxPayloadPerReport, packet.Length - offset);
            _chunkBuf[0] = 0x00; // Report ID 0
            packet.Slice(offset, chunkLen).Span.CopyTo(_chunkBuf.AsSpan(1, chunkLen));
            if (1 + chunkLen < _outputReportLength)
                Array.Clear(_chunkBuf, 1 + chunkLen, _outputReportLength - 1 - chunkLen);

            await _stream!.WriteAsync(_chunkBuf.AsMemory(0, _outputReportLength), ct);
            offset += chunkLen;
        }
    }

    private async Task SendRawAsync(ReadOnlyMemory<byte> packet, CancellationToken ct = default)
    {
        if (!IsConnected) return;

        await _writeLock.WaitAsync(ct);
        try
        {
            if (_stream == null) return;
            await WritePacketLockedAsync(packet, ct);
        }
        catch
        {
            Disconnect();
        }
        finally
        {
            _writeLock.Release();
        }
    }

    public async Task SendLedsAsync(ReadOnlyMemory<RgbColor> leds, bool clearUnusedTail = false, CancellationToken ct = default)
    {
        if (!IsConnected) return;

        await _writeLock.WaitAsync(ct);
        try
        {
            if (_stream == null) return;
            int len = _protocol.WriteSyncScreenFrame(leds.Span, clearUnusedTail, _framePacketBuf);
            await WritePacketLockedAsync(_framePacketBuf.AsMemory(0, len), ct);
        }
        catch
        {
            Disconnect();
        }
        finally
        {
            _writeLock.Release();
        }
    }

    public Task SendSolidColorAsync(RgbColor color, int lampsAmount, CancellationToken ct = default)
    {
        if (!IsConnected) return Task.CompletedTask;
        byte[] packet = _protocol.BuildSolidColorSection(color, lampsAmount);
        return SendRawAsync(packet, ct);
    }

    public async Task TurnOffAsync(int lampsAmount, CancellationToken ct = default)
    {
        if (!IsConnected) return;
        // Send both 0x97 (fw >= 1.8.0) and black section LED (for older fw compatibility)
        await SendRawAsync(_protocol.BuildTurnOffLight(), ct);
        await SendRawAsync(_protocol.BuildSolidColorSection(RgbColor.Black, lampsAmount), ct);
    }

    public void Dispose()
    {
        Disconnect();
        _writeLock.Dispose();
    }
}
