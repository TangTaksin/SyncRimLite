using SyncRimLite.Engine;
using SyncRimLite.Models;
using SyncRimLite.SystemIntegration;
using SyncRimLite.UI;

namespace SyncRimLite;

internal static class Program
{
    [STAThread]
    private static void Main(string[] args)
    {
        if (args.Any(a => a.Equals("--version", StringComparison.OrdinalIgnoreCase) ||
                          a.Equals("-v", StringComparison.OrdinalIgnoreCase)))
        {
            Console.WriteLine(AppInfo.NameWithVersion);
            return;
        }

        bool selfTest = args.Any(a => a.Equals("--self-test", StringComparison.OrdinalIgnoreCase));
        if (selfTest)
        {
            RunSelfTest();
            return;
        }

        using var mutex = new Mutex(true, "SyncRimLite_SingleInstance_Mutex", out bool createdNew);
        if (!createdNew)
        {
            MessageBox.Show($"{AppInfo.AppName} is already running in the system tray.", AppInfo.NameWithVersion,
                MessageBoxButtons.OK, MessageBoxIcon.Information);
            return;
        }

        StartupManager.MigrateLegacyIfNeeded();

        ApplicationConfiguration.Initialize();

        bool startMinimized = args.Any(a => a.Equals("--minimized", StringComparison.OrdinalIgnoreCase));
        var config = AppConfig.Load();
        using var engine = new LightEngine(config);
        using var mainForm = new MainForm(engine, startMinimized);

        Application.Run(mainForm);
    }

    private static void RunSelfTest()
    {
        Console.WriteLine($"APP={AppInfo.NameWithVersion}");
        var devices = Hardware.Win32Hid.EnumerateSyncLightDevices();
        Console.WriteLine($"HID_COUNT={devices.Count}");
        foreach (var d in devices)
            Console.WriteLine($"HID_DEV=VID:{d.VendorId:X4} PID:{d.ProductId:X4} OutLen:{d.OutputReportLength} InLen:{d.InputReportLength} Path:{d.DevicePath}");

        using var dxgi = new Capture.DxgiScreenCapturer();
        dxgi.EnsureInitialized(0);
        Console.WriteLine($"DXGI_OK={dxgi.UsingDxgi}");

        var proto = new Hardware.SyncLightProtocol();
        var testLeds = new RgbColor[65];
        Array.Fill(testLeds, new RgbColor(255, 150, 0));
        var pkt = proto.BuildSyncScreenFrame(testLeds, clearUnusedTail: true);
        Console.WriteLine($"PROTO_LEN={pkt.Length} HEX={Convert.ToHexString(pkt)}");

        double ramMb = System.Diagnostics.Process.GetCurrentProcess().WorkingSet64 / (1024.0 * 1024.0);
        Console.WriteLine($"RAM_MB={ramMb:0.0}");
    }
}
