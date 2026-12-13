using System.Text.Json;

namespace SyncRimLite.Models;

public enum LightMode
{
    Off = 0,
    ScreenSync = 1,
    StaticColor = 2,
    Effect = 3,
    AudioReactive = 4
}

public enum CustomEffectKind
{
    RainbowWave = 0,
    Breathing = 1,
    SunsetGlow = 2,
    CyberNeon = 3,
    WarmFire = 4,
    OceanPulse = 5
}

public enum AudioVisualizerKind
{
    SpectrumEdge = 0,
    BassPulse = 1,
    SymmetricVu = 2
}

public sealed class AppConfig
{
    public LightMode Mode { get; set; } = LightMode.ScreenSync;
    public LightMode LastActiveMode { get; set; } = LightMode.ScreenSync;

    // Hardware geometry (pre-configured for 27" 3-side 65-LED strip, CCW)
    public int LeftLeds { get; set; } = 17;
    public int TopLeds { get; set; } = 31;
    public int RightLeds { get; set; } = 17;
    public int BottomLeds { get; set; } = 0;
    public bool CounterClockwise { get; set; } = true; // installationMethod = 1 (Right->Top->Left)
    public string WireMap { get; set; } = "RGB";
    public int MonitorIndex { get; set; } = 0;
    public bool LightCompression { get; set; } = true; // USB 500mA current limiter

    // Global brightness & color tuning
    public int Brightness { get; set; } = 100; // 0..100
    public double Saturation { get; set; } = 1.45; // 0.5..3.0
    public double Gamma { get; set; } = 1.8; // 1.0..3.0
    public double Smoothing { get; set; } = 0.35; // 0.05..1.0 (higher = snappier, lower = smoother)
    public int TargetFps { get; set; } = 60; // 15..60
    public bool BlackBarDetection { get; set; } = true;
    public int BlackThreshold { get; set; } = 14; // 0..40
    public double SampleDepthPercent { get; set; } = 12.0; // 5..30% of edge

    // Static color
    public byte StaticR { get; set; } = 255;
    public byte StaticG { get; set; } = 150;
    public byte StaticB { get; set; } = 0;

    // Custom effects
    public CustomEffectKind EffectKind { get; set; } = CustomEffectKind.RainbowWave;
    public int EffectSpeed { get; set; } = 50; // 1..100

    // Audio reactive
    public AudioVisualizerKind AudioKind { get; set; } = AudioVisualizerKind.SpectrumEdge;
    public double AudioSensitivity { get; set; } = 1.8; // 0.5..5.0

    // Auto Schedule (default 19:00 - 06:00)
    public bool ScheduleEnabled { get; set; } = false;
    public int ScheduleStartHour { get; set; } = 19;
    public int ScheduleStartMinute { get; set; } = 0;
    public int ScheduleEndHour { get; set; } = 6;
    public int ScheduleEndMinute { get; set; } = 0;

    // System integration
    public bool AutoSleep { get; set; } = true;
    public bool StartMinimized { get; set; } = false;
    public bool RunAtStartup { get; set; } = true;
    public bool EnableHotkeys { get; set; } = true;

    public bool IsWithinSchedule(DateTime now)
    {
        int nowMin = now.Hour * 60 + now.Minute;
        int startMin = Math.Clamp(ScheduleStartHour, 0, 23) * 60 + Math.Clamp(ScheduleStartMinute, 0, 59);
        int endMin = Math.Clamp(ScheduleEndHour, 0, 23) * 60 + Math.Clamp(ScheduleEndMinute, 0, 59);
        if (startMin == endMin) return true;
        return startMin < endMin
            ? nowMin >= startMin && nowMin < endMin
            : nowMin >= startMin || nowMin < endMin;
    }

    public int TotalLeds => Math.Clamp(LeftLeds + TopLeds + RightLeds + BottomLeds, 1, 254);

    private static readonly string ConfigDir =
        Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), AppInfo.AppName);
    private static readonly string ConfigPath = Path.Combine(ConfigDir, "config.json");
    private static readonly string LegacyConfigPath =
        Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "SyncLightLite", "config.json");
    private static readonly JsonSerializerOptions JsonOpts = new() { WriteIndented = true };

    public static AppConfig Load()
    {
        try
        {
            if (File.Exists(ConfigPath))
            {
                string json = File.ReadAllText(ConfigPath);
                var cfg = JsonSerializer.Deserialize<AppConfig>(json);
                if (cfg != null) return cfg;
            }
            else if (File.Exists(LegacyConfigPath))
            {
                string json = File.ReadAllText(LegacyConfigPath);
                var cfg = JsonSerializer.Deserialize<AppConfig>(json);
                if (cfg != null)
                {
                    cfg.Save();
                    return cfg;
                }
            }
        }
        catch { /* fallback to defaults */ }
        return new AppConfig();
    }

    public void Save()
    {
        try
        {
            Directory.CreateDirectory(ConfigDir);
            File.WriteAllText(ConfigPath, JsonSerializer.Serialize(this, JsonOpts));
        }
        catch { /* ignore save errors */ }
    }
}
