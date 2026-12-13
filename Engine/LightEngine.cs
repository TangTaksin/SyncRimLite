using System.Diagnostics;
using SyncRimLite.Capture;
using SyncRimLite.Hardware;
using SyncRimLite.Models;

namespace SyncRimLite.Engine;

public sealed class LightEngine : IDisposable
{
    private readonly SyncLightDevice _device;
    private readonly DxgiScreenCapturer _screenCapturer = new();
    private readonly ScreenColorProcessor _colorProcessor = new();
    private readonly WasapiAudioCapturer _audioCapturer = new();
    private readonly AudioAnalysisSnapshot _audioSnap = new();

    private readonly object _configLock = new();
    private readonly object _previewLock = new();

    private AppConfig _config;
    private CancellationTokenSource? _cts;
    private Task? _loopTask;

    private RgbColor[] _rawScreenBuffer = new RgbColor[254];
    private RgbColor[] _previewBuffer = new RgbColor[254];
    private RgbColor[] _wireBuffer = new RgbColor[254];
    private RgbColor[] _uiPreviewSnapshot = new RgbColor[65];

    private volatile bool _isSleeping;
    private volatile bool _isScheduleOff;
    private volatile bool _manualScheduleOverride;
    private bool? _lastScheduleInWindow;
    private volatile bool _dirty = true;
    private volatile AppConfig _configSnapshot;
    private readonly RgbColor[] _lastSentWireBuffer = new RgbColor[254];
    private int _lastSentLedCount = -1;
    private readonly FrameProcessCallback _screenSampleCallback;
    private AppConfig _activeSampleCfg = null!;
    private int _activeSampleTotalLeds;
    private volatile bool _tailCleared;
    private double _currentFps;

    public SyncLightDevice Device => _device;
    public double CurrentFps => _currentFps;
    public bool IsSleeping => _isSleeping;
    public bool IsScheduleOff => _isScheduleOff;
    public bool UsingDxgi => _screenCapturer.UsingDxgi;

    public event Action<bool>? ConnectionChanged;
    public event Action<LightMode>? ModeChangedExternally;

    public LightEngine(AppConfig initialConfig)
    {
        _config = initialConfig;
        _configSnapshot = CloneConfig(initialConfig);
        unsafe { _screenSampleCallback = OnScreenFrameCaptured; }
        _device = new SyncLightDevice();
        _device.ConnectionChanged += connected =>
        {
            _lastSentLedCount = -1;
            if (connected)
            {
                _dirty = true;
                _tailCleared = false;
            }
            ConnectionChanged?.Invoke(connected);
        };
        _device.HardwareSyncButtonPressed += _ =>
        {
            ToggleScreenSync();
        };
    }

    private static AppConfig CloneConfig(AppConfig src)
    {
        return new AppConfig
        {
            Mode = src.Mode,
            LastActiveMode = src.LastActiveMode,
            LeftLeds = src.LeftLeds,
            TopLeds = src.TopLeds,
            RightLeds = src.RightLeds,
            BottomLeds = src.BottomLeds,
            CounterClockwise = src.CounterClockwise,
            WireMap = src.WireMap,
            MonitorIndex = src.MonitorIndex,
            LightCompression = src.LightCompression,
            Brightness = src.Brightness,
            Saturation = src.Saturation,
            Gamma = src.Gamma,
            Smoothing = src.Smoothing,
            TargetFps = src.TargetFps,
            BlackBarDetection = src.BlackBarDetection,
            BlackThreshold = src.BlackThreshold,
            SampleDepthPercent = src.SampleDepthPercent,
            StaticR = src.StaticR,
            StaticG = src.StaticG,
            StaticB = src.StaticB,
            EffectKind = src.EffectKind,
            EffectSpeed = src.EffectSpeed,
            AudioKind = src.AudioKind,
            AudioSensitivity = src.AudioSensitivity,
            ScheduleEnabled = src.ScheduleEnabled,
            ScheduleStartHour = src.ScheduleStartHour,
            ScheduleStartMinute = src.ScheduleStartMinute,
            ScheduleEndHour = src.ScheduleEndHour,
            ScheduleEndMinute = src.ScheduleEndMinute,
            AutoSleep = src.AutoSleep,
            StartMinimized = src.StartMinimized,
            RunAtStartup = src.RunAtStartup,
            EnableHotkeys = src.EnableHotkeys
        };
    }

    public AppConfig GetConfigSnapshot() => _configSnapshot;

    private unsafe void OnScreenFrameCaptured(byte* data, int w, int h, int pitch)
    {
        _colorProcessor.SampleScreenToLeds(
            data, w, h, pitch, _activeSampleCfg,
            _rawScreenBuffer.AsSpan(0, _activeSampleTotalLeds));
    }

    private async Task SendWireBufferIfChangedAsync(int totalLeds, bool forceSend, CancellationToken ct)
    {
        if (!_device.IsConnected)
        {
            _lastSentLedCount = -1;
            return;
        }

        bool clearTail = !_tailCleared;
        var current = _wireBuffer.AsSpan(0, totalLeds);
        bool changed = forceSend || clearTail || _lastSentLedCount != totalLeds ||
                       !current.SequenceEqual(_lastSentWireBuffer.AsSpan(0, totalLeds));
        if (!changed) return;

        _tailCleared = true;
        current.CopyTo(_lastSentWireBuffer.AsSpan(0, totalLeds));
        _lastSentLedCount = totalLeds;
        await _device.SendLedsAsync(_wireBuffer.AsMemory(0, totalLeds), clearTail, ct);
        if (!_device.IsConnected)
            _lastSentLedCount = -1;
    }

    public void UpdateConfig(Action<AppConfig> mutator, bool save = true, bool resetScheduleCheck = false)
    {
        lock (_configLock)
        {
            var prevMode = _config.Mode;
            mutator(_config);
            if (_config.Mode != LightMode.Off)
                _config.LastActiveMode = _config.Mode;
            if (prevMode != _config.Mode)
            {
                _colorProcessor.ResetSmoothing();
                if (_isScheduleOff && _config.Mode != LightMode.Off)
                {
                    _manualScheduleOverride = true;
                    _isScheduleOff = false;
                }
            }
            if (resetScheduleCheck)
            {
                _manualScheduleOverride = false;
                _lastScheduleInWindow = null;
            }
            _configSnapshot = CloneConfig(_config);
            if (save) _config.Save();
        }
        _dirty = true;
    }

    public void TogglePower()
    {
        LightMode newMode;
        lock (_configLock)
        {
            if (_isScheduleOff || _config.Mode == LightMode.Off)
            {
                _manualScheduleOverride = _isScheduleOff;
                _isScheduleOff = false;
                _config.Mode = _config.LastActiveMode == LightMode.Off ? LightMode.ScreenSync : _config.LastActiveMode;
            }
            else
            {
                _config.Mode = LightMode.Off;
            }
            newMode = _config.Mode;
            _configSnapshot = CloneConfig(_config);
            _config.Save();
        }
        _dirty = true;
        ModeChangedExternally?.Invoke(newMode);
    }

    public void ToggleScreenSync()
    {
        LightMode newMode;
        lock (_configLock)
        {
            if (_isScheduleOff)
            {
                _manualScheduleOverride = true;
                _isScheduleOff = false;
            }
            _config.Mode = _config.Mode == LightMode.ScreenSync ? LightMode.StaticColor : LightMode.ScreenSync;
            _config.LastActiveMode = _config.Mode;
            newMode = _config.Mode;
            _configSnapshot = CloneConfig(_config);
            _config.Save();
        }
        _colorProcessor.ResetSmoothing();
        _dirty = true;
        ModeChangedExternally?.Invoke(newMode);
    }

    public void ToggleAudioReactive()
    {
        LightMode newMode;
        lock (_configLock)
        {
            if (_isScheduleOff)
            {
                _manualScheduleOverride = true;
                _isScheduleOff = false;
            }
            _config.Mode = _config.Mode == LightMode.AudioReactive ? LightMode.ScreenSync : LightMode.AudioReactive;
            _config.LastActiveMode = _config.Mode;
            newMode = _config.Mode;
            _configSnapshot = CloneConfig(_config);
            _config.Save();
        }
        _colorProcessor.ResetSmoothing();
        _dirty = true;
        ModeChangedExternally?.Invoke(newMode);
    }

    public void SetSleeping(bool sleeping)
    {
        bool autoSleep;
        lock (_configLock) autoSleep = _config.AutoSleep;
        if (!autoSleep && sleeping) return;

        if (_isSleeping != sleeping)
        {
            _isSleeping = sleeping;
            _dirty = true;
            if (sleeping && _device.IsConnected)
            {
                int total = GetConfigSnapshot().TotalLeds;
                _ = _device.TurnOffAsync(total);
            }
        }
    }

    public RgbColor[] CopyPreviewColors()
    {
        lock (_previewLock)
        {
            var copy = new RgbColor[_uiPreviewSnapshot.Length];
            Array.Copy(_uiPreviewSnapshot, copy, copy.Length);
            return copy;
        }
    }

    public void Start()
    {
        if (_loopTask != null) return;
        _cts = new CancellationTokenSource();
        _loopTask = Task.Run(() => RunLoopAsync(_cts.Token));
    }

    public async Task StopAndTurnOffAsync()
    {
        try { _cts?.Cancel(); } catch { }
        if (_loopTask != null)
        {
            try { await _loopTask; } catch { }
            _loopTask = null;
        }

        _audioCapturer.Stop();
        _screenCapturer.ReleaseDxgi();

        if (_device.IsConnected)
        {
            int total = GetConfigSnapshot().TotalLeds;
            await _device.TurnOffAsync(total);
        }
    }

    private async Task RunLoopAsync(CancellationToken ct)
    {
        var clock = Stopwatch.StartNew();
        var fpsSw = Stopwatch.StartNew();
        int fpsFrames = 0;
        long lastConnectAttemptMs = -5000;
        bool hasScreenFrame = false;
        long lastScheduleCheckMs = -2000;
        bool screenNeedsPipeline = false;

        while (!ct.IsCancellationRequested)
        {
            try
            {
                var cfg = GetConfigSnapshot();
                int totalLeds = cfg.TotalLeds;

                // Evaluate Auto Schedule (e.g. 19:00 - 06:00) with manual override support
                if (_dirty || _lastScheduleInWindow == null || clock.ElapsedMilliseconds - lastScheduleCheckMs >= 1000)
                {
                    lastScheduleCheckMs = clock.ElapsedMilliseconds;
                    EvaluateSchedule(cfg);
                    cfg = GetConfigSnapshot();
                    totalLeds = cfg.TotalLeds;
                }

                // Auto-connect / reconnect if disconnected
                if (!_device.IsConnected)
                {
                    if (clock.ElapsedMilliseconds - lastConnectAttemptMs >= 1500)
                    {
                        lastConnectAttemptMs = clock.ElapsedMilliseconds;
                        await _device.TryConnectAsync(ct);
                    }
                }

                bool lightsPaused = _isSleeping || _isScheduleOff || cfg.Mode == LightMode.Off;

                // Manage capture subsystems so idle modes use 0% CPU
                if (lightsPaused || cfg.Mode != LightMode.ScreenSync)
                {
                    if (_screenCapturer.UsingDxgi)
                        _screenCapturer.ReleaseDxgi();
                    hasScreenFrame = false;
                    screenNeedsPipeline = false;
                }

                if (lightsPaused || cfg.Mode != LightMode.AudioReactive)
                {
                    if (_audioCapturer.IsRunning)
                        _audioCapturer.Stop();
                }

                // Sleep / Schedule Off / Off mode
                if (lightsPaused)
                {
                    if (_dirty)
                    {
                        _dirty = false;
                        _lastSentLedCount = -1;
                        UpdatePreview(ReadOnlySpan<RgbColor>.Empty, totalLeds);
                        if (_device.IsConnected)
                            await _device.TurnOffAsync(totalLeds, ct);
                    }
                    _currentFps = 0;
                    await Task.Delay(120, ct);
                    continue;
                }

                // Static Color mode (zero CPU when unchanged)
                if (cfg.Mode == LightMode.StaticColor)
                {
                    if (_dirty)
                    {
                        _dirty = false;
                        _lastSentLedCount = -1;
                        var baseColor = new RgbColor(cfg.StaticR, cfg.StaticG, cfg.StaticB)
                            .Scale(cfg.Brightness / 100.0);
                        var previewSpan = _previewBuffer.AsSpan(0, totalLeds);
                        previewSpan.Fill(baseColor);
                        UpdatePreview(previewSpan, totalLeds);

                        if (_device.IsConnected)
                        {
                            var wireColor = baseColor
                                .ApplyLightCompression(cfg.LightCompression)
                                .Reorder(cfg.WireMap);
                            await _device.SendSolidColorAsync(wireColor, totalLeds, ct);
                        }
                    }
                    _currentFps = 0;
                    await Task.Delay(80, ct);
                    continue;
                }

                int baseFps = Math.Clamp(cfg.TargetFps, 15, 60);
                int targetFps = cfg.Mode == LightMode.Effect ? Math.Min(baseFps, 30) : baseFps;
                double frameBudgetMs = 1000.0 / targetFps;
                long frameStart = clock.ElapsedMilliseconds;

                if (cfg.Mode == LightMode.ScreenSync)
                {
                    _activeSampleCfg = cfg;
                    _activeSampleTotalLeds = totalLeds;
                    var res = _screenCapturer.CaptureAndProcess(
                        cfg.MonitorIndex,
                        timeoutMs: Math.Max(4, (int)(frameBudgetMs * 0.75)),
                        _screenSampleCallback);

                    if (res == CaptureFrameResult.NewFrame)
                    {
                        hasScreenFrame = true;
                        screenNeedsPipeline = true;
                    }

                    bool wasDirty = _dirty;
                    if (wasDirty)
                    {
                        _dirty = false;
                        screenNeedsPipeline = true;
                    }

                    if (hasScreenFrame && screenNeedsPipeline)
                    {
                        bool stillActive = _colorProcessor.ApplyColorPipeline(
                            _rawScreenBuffer.AsSpan(0, totalLeds),
                            cfg,
                            _previewBuffer.AsSpan(0, totalLeds),
                            _wireBuffer.AsSpan(0, totalLeds));
                        screenNeedsPipeline = stillActive;

                        UpdatePreview(_previewBuffer.AsSpan(0, totalLeds), totalLeds);

                        await SendWireBufferIfChangedAsync(totalLeds, wasDirty, ct);
                    }
                }
                else if (cfg.Mode == LightMode.Effect)
                {
                    var previewSpan = _previewBuffer.AsSpan(0, totalLeds);
                    var wireSpan = _wireBuffer.AsSpan(0, totalLeds);
                    CustomEffects.RenderEffect(cfg.EffectKind, clock.Elapsed.TotalSeconds, cfg.EffectSpeed, previewSpan);
                    ScaleAndMapForWire(previewSpan, wireSpan, cfg);
                    UpdatePreview(previewSpan, totalLeds);

                    bool wasDirty = _dirty;
                    if (wasDirty) _dirty = false;
                    await SendWireBufferIfChangedAsync(totalLeds, wasDirty, ct);
                }
                else if (cfg.Mode == LightMode.AudioReactive)
                {
                    if (!_audioCapturer.IsRunning)
                        _audioCapturer.Start();

                    _audioCapturer.ReadSnapshot(cfg.AudioSensitivity, _audioSnap);
                    var previewSpan = _previewBuffer.AsSpan(0, totalLeds);
                    var wireSpan = _wireBuffer.AsSpan(0, totalLeds);
                    CustomEffects.RenderAudio(cfg.AudioKind, _audioSnap, clock.Elapsed.TotalSeconds, previewSpan);
                    ScaleAndMapForWire(previewSpan, wireSpan, cfg);
                    UpdatePreview(previewSpan, totalLeds);

                    bool wasDirty = _dirty;
                    if (wasDirty) _dirty = false;
                    await SendWireBufferIfChangedAsync(totalLeds, wasDirty, ct);
                }

                // FPS counter
                fpsFrames++;
                if (fpsSw.ElapsedMilliseconds >= 1000)
                {
                    _currentFps = fpsFrames * 1000.0 / fpsSw.ElapsedMilliseconds;
                    fpsFrames = 0;
                    fpsSw.Restart();
                }

                int elapsed = (int)(clock.ElapsedMilliseconds - frameStart);
                int sleepMs = (int)Math.Round(frameBudgetMs - elapsed);
                if (sleepMs > 0)
                    await Task.Delay(sleepMs, ct);
            }
            catch (OperationCanceledException)
            {
                break;
            }
            catch
            {
                await Task.Delay(150, ct);
            }
        }
    }

    private void EvaluateSchedule(AppConfig cfg)
    {
        if (!cfg.ScheduleEnabled)
        {
            if (_isScheduleOff)
            {
                _isScheduleOff = false;
                _dirty = true;
            }
            _manualScheduleOverride = false;
            _lastScheduleInWindow = null;
            return;
        }

        bool inWindow = cfg.IsWithinSchedule(DateTime.Now);

        if (_lastScheduleInWindow == null)
        {
            // Initial evaluation on startup or schedule edit
            _lastScheduleInWindow = inWindow;
            if (!inWindow && !_manualScheduleOverride)
            {
                _isScheduleOff = true;
                _dirty = true;
            }
            else if (inWindow)
            {
                _isScheduleOff = false;
                _dirty = true;
            }
            return;
        }

        if (inWindow != _lastScheduleInWindow.Value)
        {
            // Crossed a schedule boundary (e.g., 19:00 or 06:00)
            _lastScheduleInWindow = inWindow;
            _manualScheduleOverride = false;

            if (inWindow)
            {
                _isScheduleOff = false;
                LightMode restoredMode;
                lock (_configLock)
                {
                    if (_config.Mode == LightMode.Off)
                        _config.Mode = _config.LastActiveMode == LightMode.Off ? LightMode.ScreenSync : _config.LastActiveMode;
                    _configSnapshot = CloneConfig(_config);
                    restoredMode = _config.Mode;
                }
                _dirty = true;
                ModeChangedExternally?.Invoke(restoredMode);
            }
            else
            {
                _isScheduleOff = true;
                _dirty = true;
                ModeChangedExternally?.Invoke(LightMode.Off);
            }
        }
    }

    private static void ScaleAndMapForWire(Span<RgbColor> previewSpan, Span<RgbColor> wireSpan, AppConfig cfg)
    {
        double bright = Math.Clamp(cfg.Brightness / 100.0, 0.0, 1.0);
        for (int i = 0; i < previewSpan.Length; i++)
        {
            var scaled = previewSpan[i].Scale(bright);
            previewSpan[i] = scaled;
            wireSpan[i] = scaled
                .ApplyLightCompression(cfg.LightCompression)
                .Reorder(cfg.WireMap);
        }
    }

    private void UpdatePreview(ReadOnlySpan<RgbColor> colors, int totalLeds)
    {
        lock (_previewLock)
        {
            if (_uiPreviewSnapshot.Length != totalLeds)
                _uiPreviewSnapshot = new RgbColor[totalLeds];

            if (colors.IsEmpty)
                Array.Clear(_uiPreviewSnapshot);
            else
                colors.CopyTo(_uiPreviewSnapshot);
        }
    }

    public void Dispose()
    {
        try { _cts?.Cancel(); } catch { }
        _audioCapturer.Dispose();
        _screenCapturer.Dispose();
        _device.Dispose();
        _cts?.Dispose();
    }
}
