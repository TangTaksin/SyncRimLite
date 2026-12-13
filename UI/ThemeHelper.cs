using System.Drawing.Drawing2D;
using System.Runtime.InteropServices;

namespace SyncRimLite.UI;

public static class ThemeHelper
{
    public static readonly Color BgWindow = Color.FromArgb(18, 19, 24);
    public static readonly Color BgCard = Color.FromArgb(26, 28, 36);
    public static readonly Color BgControl = Color.FromArgb(36, 39, 50);
    public static readonly Color BgControlHover = Color.FromArgb(48, 52, 66);
    public static readonly Color Accent = Color.FromArgb(99, 102, 241); // Indigo
    public static readonly Color AccentActive = Color.FromArgb(79, 70, 229);
    public static readonly Color Success = Color.FromArgb(34, 197, 94);
    public static readonly Color Warning = Color.FromArgb(245, 158, 11);
    public static readonly Color Danger = Color.FromArgb(239, 68, 68);
    public static readonly Color TextPrimary = Color.FromArgb(240, 242, 248);
    public static readonly Color TextMuted = Color.FromArgb(152, 160, 178);
    public static readonly Color BorderSubtle = Color.FromArgb(46, 50, 64);

    [DllImport("dwmapi.dll")]
    private static extern int DwmSetWindowAttribute(nint hwnd, int attr, ref int attrValue, int attrSize);

    [DllImport("user32.dll", SetLastError = true)]
    private static extern bool DestroyIcon(nint hIcon);

    [DllImport("kernel32.dll")]
    private static extern bool SetProcessWorkingSetSize(nint hProcess, nint minSize, nint maxSize);

    public static void TrimWorkingSet()
    {
        try
        {
            GC.Collect(2, GCCollectionMode.Optimized, false);
            SetProcessWorkingSetSize(System.Diagnostics.Process.GetCurrentProcess().Handle, new nint(-1), new nint(-1));
        }
        catch { }
    }

    public static void EnableDarkTitleBar(nint hwnd)
    {
        int dark = 1;
        // DWMWA_USE_IMMERSIVE_DARK_MODE (Windows 10 20H1+ / Windows 11)
        DwmSetWindowAttribute(hwnd, 20, ref dark, sizeof(int));
    }

    public static Button CreateFlatButton(string text, int width = 100, int height = 34)
    {
        var btn = new Button
        {
            Text = text,
            Width = width,
            Height = height,
            FlatStyle = FlatStyle.Flat,
            BackColor = BgControl,
            ForeColor = TextPrimary,
            Font = new Font("Segoe UI Semibold", 9.5f, FontStyle.Regular),
            Cursor = Cursors.Hand
        };
        btn.FlatAppearance.BorderSize = 1;
        btn.FlatAppearance.BorderColor = BorderSubtle;
        btn.FlatAppearance.MouseOverBackColor = BgControlHover;
        return btn;
    }

    public static Label CreateLabel(string text, float size = 9.5f, bool muted = false, bool bold = false)
    {
        return new Label
        {
            Text = text,
            AutoSize = true,
            ForeColor = muted ? TextMuted : TextPrimary,
            Font = new Font("Segoe UI", size, bold ? FontStyle.Bold : FontStyle.Regular)
        };
    }

    public static Icon CreateAppIcon()
    {
        using var bmp = new Bitmap(32, 32);
        using (var g = Graphics.FromImage(bmp))
        {
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.Clear(Color.Transparent);

            // Outer ambient gradient ring
            using var ringBrush = new LinearGradientBrush(
                new Rectangle(2, 2, 28, 28),
                Color.FromArgb(0, 212, 255),
                Color.FromArgb(168, 85, 247),
                45f);
            using var ringPen = new Pen(ringBrush, 4.5f);
            g.DrawEllipse(ringPen, 4, 4, 24, 24);

            // Inner dark monitor center
            using var centerBrush = new SolidBrush(Color.FromArgb(24, 26, 34));
            g.FillEllipse(centerBrush, 8, 8, 16, 16);

            // Bright dot
            using var dotBrush = new SolidBrush(Color.FromArgb(255, 190, 60));
            g.FillEllipse(dotBrush, 13, 13, 6, 6);
        }

        nint hIcon = bmp.GetHicon();
        try
        {
            return (Icon)Icon.FromHandle(hIcon).Clone();
        }
        finally
        {
            DestroyIcon(hIcon);
        }
    }
}
