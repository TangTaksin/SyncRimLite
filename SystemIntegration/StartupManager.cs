using Microsoft.Win32;
using SyncRimLite.Models;

namespace SyncRimLite.SystemIntegration;

public static class StartupManager
{
    private const string RunKeyPath = @"Software\Microsoft\Windows\CurrentVersion\Run";
    private const string AppName = AppInfo.AppName;
    private const string LegacyAppName = "SyncLightLite";

    public static bool IsEnabled()
    {
        try
        {
            using var key = Registry.CurrentUser.OpenSubKey(RunKeyPath, writable: false);
            return key?.GetValue(AppName) is string val && !string.IsNullOrWhiteSpace(val);
        }
        catch
        {
            return false;
        }
    }

    public static void MigrateLegacyIfNeeded()
    {
        try
        {
            using var key = Registry.CurrentUser.OpenSubKey(RunKeyPath, writable: true);
            if (key == null) return;

            bool hasCurrent = key.GetValue(AppName) is string curVal && !string.IsNullOrWhiteSpace(curVal);
            bool hasLegacy = key.GetValue(LegacyAppName) is string legVal && !string.IsNullOrWhiteSpace(legVal);
            if (!hasCurrent && hasLegacy)
            {
                string? exePath = Environment.ProcessPath;
                if (!string.IsNullOrWhiteSpace(exePath))
                {
                    key.SetValue(AppName, $"\"{exePath}\" --minimized");
                    key.DeleteValue(LegacyAppName, throwOnMissingValue: false);
                }
            }
        }
        catch { /* ignore registry errors */ }
    }

    public static void SetEnabled(bool enable)
    {
        try
        {
            using var key = Registry.CurrentUser.OpenSubKey(RunKeyPath, writable: true);
            if (key == null) return;

            if (enable)
            {
                string? exePath = Environment.ProcessPath;
                if (!string.IsNullOrWhiteSpace(exePath))
                    key.SetValue(AppName, $"\"{exePath}\" --minimized");
            }
            else
            {
                key.DeleteValue(AppName, throwOnMissingValue: false);
            }

            key.DeleteValue(LegacyAppName, throwOnMissingValue: false);
        }
        catch { /* ignore registry errors */ }
    }
}
