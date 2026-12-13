using System.Reflection;

namespace SyncRimLite.Models;

public static class AppInfo
{
    public const string AppName = "SyncRimLite";

    public static string Version { get; } = ResolveVersion();

    public static string DisplayVersion => $"v{Version}";

    public static string NameWithVersion => $"{AppName} {DisplayVersion}";

    private static string ResolveVersion()
    {
        var assembly = typeof(AppInfo).Assembly;
        var infoVer = assembly.GetCustomAttribute<AssemblyInformationalVersionAttribute>()?.InformationalVersion;
        if (!string.IsNullOrWhiteSpace(infoVer))
        {
            int plusIdx = infoVer.IndexOf('+');
            return plusIdx >= 0 ? infoVer[..plusIdx] : infoVer;
        }

        var asmVer = assembly.GetName().Version;
        if (asmVer != null)
            return $"{asmVer.Major}.{asmVer.Minor}.{Math.Max(0, asmVer.Build)}";

        return "0.0.1";
    }
}
