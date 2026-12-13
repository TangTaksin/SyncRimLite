using System.Drawing.Drawing2D;
using SyncRimLite.Models;

namespace SyncRimLite.UI;

public sealed class LedPreviewControl : Control
{
    private RgbColor[] _leds = Array.Empty<RgbColor>();
    private int _leftLeds = 17;
    private int _topLeds = 31;
    private int _rightLeds = 17;
    private int _bottomLeds;
    private bool _ccw = true;
    private string _titleLabel = AppInfo.AppName;
    private string _subtitleLabel = "";

    public LedPreviewControl()
    {
        SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer |
                 ControlStyles.UserPaint | ControlStyles.ResizeRedraw, true);
        BackColor = ThemeHelper.BgCard;
        Height = 156;
    }

    public void UpdateFrame(RgbColor[] leds, AppConfig cfg, string titleLabel, string subtitleLabel = "")
    {
        _leds = leds;
        _leftLeds = cfg.LeftLeds;
        _topLeds = cfg.TopLeds;
        _rightLeds = cfg.RightLeds;
        _bottomLeds = cfg.BottomLeds;
        _ccw = cfg.CounterClockwise;
        _titleLabel = titleLabel;
        _subtitleLabel = subtitleLabel;
        Invalidate();
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        var g = e.Graphics;
        g.SmoothingMode = SmoothingMode.AntiAlias;
        g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.ClearTypeGridFit;

        // Outer rounded card
        var cardRect = new RectangleF(0.5f, 0.5f, Width - 1.5f, Height - 1.5f);
        using (var cardPath = GraphicsExt.CreateRoundedRect(cardRect, 12f))
        using (var cardFill = new SolidBrush(ThemeHelper.BgCard))
        using (var cardPen = new Pen(ThemeHelper.BorderSubtle, 1f))
        {
            g.FillPath(cardFill, cardPath);
            g.DrawPath(cardPen, cardPath);
        }

        // Responsive 16:9-ish monitor centered nicely
        int maxW = Math.Max(140, Width - 84);
        int maxH = Math.Max(72, Height - 44);
        int monH = maxH;
        int monW = Math.Min(maxW, (int)(monH * 2.15));
        int monX = (Width - monW) / 2;
        int monY = (Height - monH) / 2;
        var monitorRect = new RectangleF(monX, monY, monW, monH);

        // Draw LEDs BEHIND the monitor bezel so glow spills out naturally!
        if (_leds.Length > 0)
        {
            int idx = 0;
            if (_ccw)
            {
                DrawEdgeVertical(g, monitorRect.Right + 9f, monitorRect.Bottom - 4f, monitorRect.Top + 4f, _rightLeds, ref idx);
                DrawEdgeHorizontal(g, monitorRect.Right - 4f, monitorRect.Left + 4f, monitorRect.Top - 9f, _topLeds, ref idx);
                DrawEdgeVertical(g, monitorRect.Left - 9f, monitorRect.Top + 4f, monitorRect.Bottom - 4f, _leftLeds, ref idx);
                DrawEdgeHorizontal(g, monitorRect.Left + 4f, monitorRect.Right - 4f, monitorRect.Bottom + 9f, _bottomLeds, ref idx);
            }
            else
            {
                DrawEdgeVertical(g, monitorRect.Left - 9f, monitorRect.Bottom - 4f, monitorRect.Top + 4f, _leftLeds, ref idx);
                DrawEdgeHorizontal(g, monitorRect.Left + 4f, monitorRect.Right - 4f, monitorRect.Top - 9f, _topLeds, ref idx);
                DrawEdgeVertical(g, monitorRect.Right + 9f, monitorRect.Top + 4f, monitorRect.Bottom - 4f, _rightLeds, ref idx);
                DrawEdgeHorizontal(g, monitorRect.Right - 4f, monitorRect.Left + 4f, monitorRect.Bottom + 9f, _bottomLeds, ref idx);
            }
        }

        // Monitor screen silhouette
        using (var monPath = GraphicsExt.CreateRoundedRect(monitorRect, 8f))
        using (var bg = new LinearGradientBrush(monitorRect, Color.FromArgb(20, 22, 30), Color.FromArgb(12, 13, 18), 90f))
        using (var border = new Pen(Color.FromArgb(62, 68, 86), 1.4f))
        {
            g.FillPath(bg, monPath);
            g.DrawPath(border, monPath);
        }

        // Center title & subtitle
        var sf = new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Center };
        if (string.IsNullOrEmpty(_subtitleLabel))
        {
            using var font = new Font("Segoe UI Semibold", 10f);
            using var brush = new SolidBrush(ThemeHelper.TextPrimary);
            g.DrawString(_titleLabel, font, brush, monitorRect, sf);
        }
        else
        {
            using var font = new Font("Segoe UI Semibold", 10f);
            using var brush = new SolidBrush(ThemeHelper.TextPrimary);
            g.DrawString(_titleLabel, font, brush, new RectangleF(monitorRect.X, monitorRect.Y + monH * 0.24f, monW, 24), sf);

            using var subFont = new Font("Segoe UI", 8.5f);
            using var subBrush = new SolidBrush(ThemeHelper.TextMuted);
            g.DrawString(_subtitleLabel, subFont, subBrush, new RectangleF(monitorRect.X, monitorRect.Y + monH * 0.54f, monW, 20), sf);
        }
    }

    private void DrawEdgeHorizontal(Graphics g, float xStart, float xEnd, float y, int count, ref int idx)
    {
        if (count <= 0) return;
        for (int i = 0; i < count && idx < _leds.Length; i++, idx++)
        {
            float t = (i + 0.5f) / count;
            float x = xStart + (xEnd - xStart) * t;
            DrawLedDot(g, x, y, _leds[idx]);
        }
    }

    private void DrawEdgeVertical(Graphics g, float x, float yStart, float yEnd, int count, ref int idx)
    {
        if (count <= 0) return;
        for (int i = 0; i < count && idx < _leds.Length; i++, idx++)
        {
            float t = (i + 0.5f) / count;
            float y = yStart + (yEnd - yStart) * t;
            DrawLedDot(g, x, y, _leds[idx]);
        }
    }

    private static void DrawLedDot(Graphics g, float x, float y, RgbColor c)
    {
        int sum = c.R + c.G + c.B;
        if (sum > 10)
        {
            using var outerGlow = new SolidBrush(Color.FromArgb(35, c.R, c.G, c.B));
            g.FillEllipse(outerGlow, x - 12f, y - 12f, 24f, 24f);

            using var innerGlow = new SolidBrush(Color.FromArgb(85, c.R, c.G, c.B));
            g.FillEllipse(innerGlow, x - 7f, y - 7f, 14f, 14f);
        }

        using var core = new SolidBrush(sum < 8 ? Color.FromArgb(38, 42, 54) : Color.FromArgb(c.R, c.G, c.B));
        g.FillEllipse(core, x - 3.3f, y - 3.3f, 6.6f, 6.6f);
    }
}
