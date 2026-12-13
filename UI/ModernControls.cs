using System.ComponentModel;
using System.Drawing.Drawing2D;

namespace SyncRimLite.UI;

public static class GraphicsExt
{
    public static GraphicsPath CreateRoundedRect(RectangleF r, float radius)
    {
        float d = Math.Min(radius * 2f, Math.Min(r.Width, r.Height));
        var path = new GraphicsPath();
        if (d <= 0.5f)
        {
            path.AddRectangle(r);
            return path;
        }
        path.AddArc(r.X, r.Y, d, d, 180, 90);
        path.AddArc(r.Right - d, r.Y, d, d, 270, 90);
        path.AddArc(r.Right - d, r.Bottom - d, d, d, 0, 90);
        path.AddArc(r.X, r.Bottom - d, d, d, 90, 90);
        path.CloseFigure();
        return path;
    }
}

public class RoundedCard : Panel
{
    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public int CornerRadius { get; set; } = 12;

    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public Color FillColor { get; set; } = ThemeHelper.BgCard;

    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public Color BorderColor { get; set; } = ThemeHelper.BorderSubtle;

    public RoundedCard()
    {
        SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer |
                 ControlStyles.UserPaint | ControlStyles.ResizeRedraw, true);
        BackColor = Color.Transparent;
        Padding = new Padding(16);
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        var g = e.Graphics;
        g.SmoothingMode = SmoothingMode.AntiAlias;
        var rect = new RectangleF(0.5f, 0.5f, Width - 1.5f, Height - 1.5f);
        using var path = GraphicsExt.CreateRoundedRect(rect, CornerRadius);
        using var fill = new SolidBrush(FillColor);
        using var pen = new Pen(BorderColor, 1f);
        g.FillPath(fill, path);
        g.DrawPath(pen, path);
    }
}

public sealed class ModernSlider : Control
{
    private int _minimum = 0;
    private int _maximum = 100;
    private int _value = 50;
    private bool _dragging;
    private bool _hovering;

    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public int Minimum
    {
        get => _minimum;
        set { _minimum = value; if (_value < _minimum) Value = _minimum; Invalidate(); }
    }

    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public int Maximum
    {
        get => _maximum;
        set { _maximum = Math.Max(_minimum + 1, value); if (_value > _maximum) Value = _maximum; Invalidate(); }
    }

    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public int Value
    {
        get => _value;
        set
        {
            int clamped = Math.Clamp(value, _minimum, _maximum);
            if (_value == clamped) return;
            _value = clamped;
            Invalidate();
            ValueChanged?.Invoke(this, EventArgs.Empty);
        }
    }

    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public Color TrackColor { get; set; } = Color.FromArgb(46, 51, 68);

    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public Color FillStartColor { get; set; } = Color.FromArgb(99, 102, 241);

    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public Color FillEndColor { get; set; } = Color.FromArgb(56, 189, 248);

    public event EventHandler? ValueChanged;

    public ModernSlider()
    {
        SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer |
                 ControlStyles.UserPaint | ControlStyles.ResizeRedraw | ControlStyles.SupportsTransparentBackColor, true);
        BackColor = Color.Transparent;
        Height = 28;
        Cursor = Cursors.Hand;
    }

    private void UpdateFromX(int x)
    {
        const float pad = 10f;
        float trackW = Math.Max(1f, Width - pad * 2f);
        float frac = Math.Clamp((x - pad) / trackW, 0f, 1f);
        Value = (int)Math.Round(_minimum + frac * (_maximum - _minimum));
    }

    protected override void OnMouseDown(MouseEventArgs e)
    {
        base.OnMouseDown(e);
        if (e.Button == MouseButtons.Left)
        {
            _dragging = true;
            Capture = true;
            UpdateFromX(e.X);
        }
    }

    protected override void OnMouseMove(MouseEventArgs e)
    {
        base.OnMouseMove(e);
        if (_dragging) UpdateFromX(e.X);
    }

    protected override void OnMouseUp(MouseEventArgs e)
    {
        base.OnMouseUp(e);
        _dragging = false;
        Capture = false;
        Invalidate();
    }

    protected override void OnMouseEnter(EventArgs e) { base.OnMouseEnter(e); _hovering = true; Invalidate(); }
    protected override void OnMouseLeave(EventArgs e) { base.OnMouseLeave(e); _hovering = false; Invalidate(); }

    protected override void OnPaint(PaintEventArgs e)
    {
        var g = e.Graphics;
        g.SmoothingMode = SmoothingMode.AntiAlias;

        const float pad = 10f;
        const float trackH = 6f;
        float trackW = Math.Max(1f, Width - pad * 2f);
        float cy = Height / 2f;
        float frac = (float)(_value - _minimum) / Math.Max(1, _maximum - _minimum);
        float thumbX = pad + frac * trackW;

        var bgRect = new RectangleF(pad, cy - trackH / 2f, trackW, trackH);
        using (var bgPath = GraphicsExt.CreateRoundedRect(bgRect, trackH / 2f))
        using (var bgBrush = new SolidBrush(TrackColor))
            g.FillPath(bgBrush, bgPath);

        float fillW = Math.Max(trackH, thumbX - pad);
        if (frac > 0.001f)
        {
            var fillRect = new RectangleF(pad, cy - trackH / 2f, fillW, trackH);
            using var fillPath = GraphicsExt.CreateRoundedRect(fillRect, trackH / 2f);
            using var grad = new LinearGradientBrush(bgRect, FillStartColor, FillEndColor, 0f);
            g.FillPath(grad, fillPath);
        }

        float thumbR = _dragging ? 8.5f : (_hovering ? 7.8f : 7f);
        if (_hovering || _dragging)
        {
            using var glow = new SolidBrush(Color.FromArgb(65, FillEndColor));
            g.FillEllipse(glow, thumbX - thumbR - 4f, cy - thumbR - 4f, (thumbR + 4f) * 2f, (thumbR + 4f) * 2f);
        }

        using (var thumbBrush = new SolidBrush(Color.White))
        using (var thumbPen = new Pen(FillStartColor, 2f))
        {
            g.FillEllipse(thumbBrush, thumbX - thumbR, cy - thumbR, thumbR * 2f, thumbR * 2f);
            g.DrawEllipse(thumbPen, thumbX - thumbR, cy - thumbR, thumbR * 2f, thumbR * 2f);
        }
    }
}

public sealed class ModernToggle : Control
{
    private bool _checked;
    private bool _hovering;

    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public bool Checked
    {
        get => _checked;
        set
        {
            if (_checked == value) return;
            _checked = value;
            Invalidate();
            CheckedChanged?.Invoke(this, EventArgs.Empty);
        }
    }

    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public Color OnColor { get; set; } = ThemeHelper.Accent;

    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public Color OffColor { get; set; } = Color.FromArgb(52, 57, 74);

    public event EventHandler? CheckedChanged;

    public ModernToggle()
    {
        SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer |
                 ControlStyles.UserPaint | ControlStyles.SupportsTransparentBackColor, true);
        BackColor = Color.Transparent;
        Size = new Size(44, 24);
        Cursor = Cursors.Hand;
    }

    protected override void OnClick(EventArgs e)
    {
        base.OnClick(e);
        Checked = !Checked;
    }

    protected override void OnMouseEnter(EventArgs e) { base.OnMouseEnter(e); _hovering = true; Invalidate(); }
    protected override void OnMouseLeave(EventArgs e) { base.OnMouseLeave(e); _hovering = false; Invalidate(); }

    protected override void OnPaint(PaintEventArgs e)
    {
        var g = e.Graphics;
        g.SmoothingMode = SmoothingMode.AntiAlias;

        var rect = new RectangleF(1f, 1f, Width - 2f, Height - 2f);
        Color baseColor = _checked ? OnColor : OffColor;
        if (_hovering)
            baseColor = ControlPaint.Light(baseColor, 0.12f);

        using (var path = GraphicsExt.CreateRoundedRect(rect, rect.Height / 2f))
        using (var brush = new SolidBrush(baseColor))
            g.FillPath(brush, path);

        float knobD = rect.Height - 6f;
        float knobX = _checked ? rect.Right - knobD - 3f : rect.Left + 3f;
        float knobY = rect.Top + 3f;

        using var knob = new SolidBrush(Color.White);
        g.FillEllipse(knob, knobX, knobY, knobD, knobD);
    }
}

public sealed class ModernPillButton : Control
{
    private bool _active;
    private bool _hovering;

    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public bool Active
    {
        get => _active;
        set { if (_active != value) { _active = value; Invalidate(); } }
    }

    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public string Subtitle { get; set; } = "";

    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public Color ActiveColor { get; set; } = ThemeHelper.Accent;

    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public Color IdleColor { get; set; } = Color.FromArgb(30, 33, 44);

    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public int CornerRadius { get; set; } = 10;

    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public bool ShowLeftIndicator { get; set; }

    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public ContentAlignment TextAlign { get; set; } = ContentAlignment.MiddleCenter;

    public ModernPillButton()
    {
        SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer |
                 ControlStyles.UserPaint | ControlStyles.ResizeRedraw | ControlStyles.SupportsTransparentBackColor, true);
        BackColor = Color.Transparent;
        ForeColor = ThemeHelper.TextPrimary;
        Font = new Font("Segoe UI Semibold", 9.5f);
        Cursor = Cursors.Hand;
        Height = 40;
    }

    protected override void OnMouseEnter(EventArgs e) { base.OnMouseEnter(e); _hovering = true; Invalidate(); }
    protected override void OnMouseLeave(EventArgs e) { base.OnMouseLeave(e); _hovering = false; Invalidate(); }

    protected override void OnPaint(PaintEventArgs e)
    {
        var g = e.Graphics;
        g.SmoothingMode = SmoothingMode.AntiAlias;
        g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.ClearTypeGridFit;

        var rect = new RectangleF(1f, 1f, Width - 2f, Height - 2f);
        Color bg = _active
            ? Color.FromArgb(46, ActiveColor.R, ActiveColor.G, ActiveColor.B)
            : (_hovering ? Color.FromArgb(40, 44, 58) : IdleColor);
        Color border = _active ? ActiveColor : (_hovering ? Color.FromArgb(72, 78, 98) : ThemeHelper.BorderSubtle);

        using (var path = GraphicsExt.CreateRoundedRect(rect, CornerRadius))
        using (var fill = new SolidBrush(bg))
        using (var pen = new Pen(border, _active ? 1.5f : 1f))
        {
            g.FillPath(fill, path);
            g.DrawPath(pen, path);
        }

        if (_active && ShowLeftIndicator)
        {
            var bar = new RectangleF(4f, 9f, 3.5f, Height - 18f);
            using var barPath = GraphicsExt.CreateRoundedRect(bar, 2f);
            using var barBrush = new SolidBrush(ActiveColor);
            g.FillPath(barBrush, barPath);
        }

        Color textColor = _active ? Color.White : (_hovering ? ThemeHelper.TextPrimary : Color.FromArgb(205, 210, 224));
        using var textBrush = new SolidBrush(textColor);

        if (string.IsNullOrEmpty(Subtitle))
        {
            var sf = new StringFormat
            {
                Alignment = TextAlign == ContentAlignment.MiddleLeft ? StringAlignment.Near : StringAlignment.Center,
                LineAlignment = StringAlignment.Center
            };
            var textRect = TextAlign == ContentAlignment.MiddleLeft
                ? new RectangleF(16, 0, Width - 22, Height)
                : new RectangleF(6, 0, Width - 12, Height);
            g.DrawString(Text, Font, textBrush, textRect, sf);
        }
        else
        {
            var sf = new StringFormat { Alignment = StringAlignment.Near, LineAlignment = StringAlignment.Near };
            g.DrawString(Text, Font, textBrush, new RectangleF(14, 9, Width - 24, 22), sf);
            using var subFont = new Font("Segoe UI", 8.2f);
            using var subBrush = new SolidBrush(ThemeHelper.TextMuted);
            g.DrawString(Subtitle, subFont, subBrush, new RectangleF(14, 31, Width - 24, 20), sf);
        }
    }
}

public sealed class ColorSwatchPill : Control
{
    private bool _hovering;
    private bool _selected;

    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public Color SwatchColor { get; set; } = Color.Orange;

    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public string LabelText { get; set; } = "";

    [DesignerSerializationVisibility(DesignerSerializationVisibility.Hidden)]
    public bool Selected
    {
        get => _selected;
        set { if (_selected != value) { _selected = value; Invalidate(); } }
    }

    public ColorSwatchPill()
    {
        SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer |
                 ControlStyles.UserPaint | ControlStyles.ResizeRedraw | ControlStyles.SupportsTransparentBackColor, true);
        BackColor = Color.Transparent;
        Size = new Size(76, 52);
        Cursor = Cursors.Hand;
    }

    protected override void OnMouseEnter(EventArgs e) { base.OnMouseEnter(e); _hovering = true; Invalidate(); }
    protected override void OnMouseLeave(EventArgs e) { base.OnMouseLeave(e); _hovering = false; Invalidate(); }

    protected override void OnPaint(PaintEventArgs e)
    {
        var g = e.Graphics;
        g.SmoothingMode = SmoothingMode.AntiAlias;
        g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.ClearTypeGridFit;

        var box = new RectangleF(4f, 4f, Width - 8f, Height - 22f);
        using (var path = GraphicsExt.CreateRoundedRect(box, 8f))
        using (var brush = new SolidBrush(SwatchColor))
        {
            g.FillPath(brush, path);
            if (_selected || _hovering)
            {
                using var pen = new Pen(_selected ? Color.White : Color.FromArgb(180, 255, 255, 255), _selected ? 2.2f : 1.2f);
                g.DrawPath(pen, path);
            }
        }

        if (!string.IsNullOrEmpty(LabelText))
        {
            using var f = new Font("Segoe UI", 7.8f);
            using var b = new SolidBrush(_selected ? ThemeHelper.TextPrimary : ThemeHelper.TextMuted);
            var sf = new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Center };
            g.DrawString(LabelText, f, b, new RectangleF(0, Height - 17, Width, 16), sf);
        }
    }
}
