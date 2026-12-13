using System.Diagnostics;
using SyncRimLite.Capture;
using SyncRimLite.Engine;
using SyncRimLite.Models;
using SyncRimLite.SystemIntegration;

namespace SyncRimLite.UI;

public sealed class MainForm : Form
{
    private enum NavPage { ScreenSync, StaticColor, Effects, Audio, Settings }

    private readonly LightEngine _engine;
    private readonly PowerAndSessionMonitor _powerMonitor = new();
    private readonly GlobalHotkeyManager _hotkeyManager = new();
    private readonly System.Windows.Forms.Timer _uiTimer = new();
    private readonly NotifyIcon _trayIcon;
    private readonly Icon _appIcon;

    private bool _allowExit;
    private bool _suppressEvents;
    private NavPage _activePage = NavPage.ScreenSync;

    // Sidebar controls
    private Label _lblConnDot = null!;
    private Label _lblConnText = null!;
    private Label _lblStats = null!;
    private ModernPillButton _btnPower = null!;
    private ModernPillButton _navSync = null!;
    private ModernPillButton _navStatic = null!;
    private ModernPillButton _navEffect = null!;
    private ModernPillButton _navAudio = null!;
    private ModernPillButton _navSettings = null!;

    // Top persistent controls
    private LedPreviewControl _preview = null!;
    private ModernSlider _trkBrightness = null!;
    private Label _lblBrightnessVal = null!;

    // Page host & pages
    private Panel _pageHost = null!;
    private Panel _pageSync = null!;
    private Panel _pageStatic = null!;
    private Panel _pageEffect = null!;
    private Panel _pageAudio = null!;
    private Panel _pageSettings = null!;

    // Screen Sync controls
    private ComboBox _cmbMonitor = null!;
    private ModernToggle _tglBlackBars = null!;
    private ModernSlider _trkFps = null!;
    private Label _lblFpsVal = null!;
    private ModernSlider _trkSmooth = null!;
    private Label _lblSmoothVal = null!;
    private ModernSlider _trkSat = null!;
    private Label _lblSatVal = null!;
    private ModernSlider _trkGamma = null!;
    private Label _lblGammaVal = null!;

    // Static Color controls
    private RoundedCard _colorPreviewCard = null!;
    private Label _lblHexColor = null!;
    private ModernSlider _trkR = null!;
    private Label _lblRVal = null!;
    private ModernSlider _trkG = null!;
    private Label _lblGVal = null!;
    private ModernSlider _trkB = null!;
    private Label _lblBVal = null!;
    private readonly List<ColorSwatchPill> _swatches = new();

    // Effects controls
    private readonly List<ModernPillButton> _effectCards = new();
    private ModernSlider _trkEffectSpeed = null!;
    private Label _lblEffectSpeedVal = null!;

    // Audio controls
    private readonly List<ModernPillButton> _audioCards = new();
    private ModernSlider _trkAudioSens = null!;
    private Label _lblAudioSensVal = null!;

    // Settings controls
    private ModernToggle _tglSchedule = null!;
    private DateTimePicker _dtpSchedStart = null!;
    private DateTimePicker _dtpSchedEnd = null!;
    private ModernToggle _tglAutoSleep = null!;
    private ModernToggle _tglHotkeys = null!;
    private ModernToggle _tglStartup = null!;
    private ModernToggle _tglStartMin = null!;
    private ModernToggle _tglCcw = null!;
    private ModernToggle _tglCompression = null!;
    private NumericUpDown _numLeft = null!;
    private NumericUpDown _numTop = null!;
    private NumericUpDown _numRight = null!;
    private NumericUpDown _numBottom = null!;
    private ComboBox _cmbWireMap = null!;

    public MainForm(LightEngine engine, bool startMinimizedArg)
    {
        _engine = engine;
        _appIcon = ThemeHelper.CreateAppIcon();

        Text = AppInfo.NameWithVersion;
        Icon = _appIcon;
        BackColor = ThemeHelper.BgWindow;
        ForeColor = ThemeHelper.TextPrimary;
        FormBorderStyle = FormBorderStyle.Sizable;
        MaximizeBox = true;
        MinimumSize = new Size(700, 560);
        Size = new Size(880, 660);
        StartPosition = FormStartPosition.CenterScreen;
        Font = new Font("Segoe UI", 9.5f);
        DoubleBuffered = true;

        _trayIcon = BuildTrayIcon();
        BuildLayout();

        var initialMode = _engine.GetConfigSnapshot().Mode;
        _activePage = ModeToPage(initialMode == LightMode.Off ? _engine.GetConfigSnapshot().LastActiveMode : initialMode);
        LoadConfigIntoUi();
        ShowPage(_activePage);

        _engine.ConnectionChanged += _ => BeginInvokeSafe(UpdateStatusHeader);
        _engine.ModeChangedExternally += _ => BeginInvokeSafe(() =>
        {
            LoadConfigIntoUi();
            UpdateStatusHeader();
        });

        _powerMonitor.SleepStateChanged += sleeping =>
        {
            _engine.SetSleeping(sleeping);
            BeginInvokeSafe(UpdateStatusHeader);
        };

        _hotkeyManager.TogglePowerPressed += () => _engine.TogglePower();
        _hotkeyManager.ToggleScreenSyncPressed += () => _engine.ToggleScreenSync();
        _hotkeyManager.ToggleAudioPressed += () => _engine.ToggleAudioReactive();

        _uiTimer.Interval = 50;
        _uiTimer.Tick += (_, _) => RefreshLivePreview();

        var cfg = _engine.GetConfigSnapshot();
        if (startMinimizedArg || cfg.StartMinimized)
        {
            WindowState = FormWindowState.Minimized;
            ShowInTaskbar = false;
        }
    }

    private static NavPage ModeToPage(LightMode mode) => mode switch
    {
        LightMode.StaticColor => NavPage.StaticColor,
        LightMode.Effect => NavPage.Effects,
        LightMode.AudioReactive => NavPage.Audio,
        _ => NavPage.ScreenSync
    };

    protected override void OnHandleCreated(EventArgs e)
    {
        base.OnHandleCreated(e);
        ThemeHelper.EnableDarkTitleBar(Handle);
        _powerMonitor.Attach(Handle);
        _hotkeyManager.Register(Handle, _engine.GetConfigSnapshot().EnableHotkeys);
    }

    protected override void OnShown(EventArgs e)
    {
        base.OnShown(e);
        _engine.Start();
        if (WindowState == FormWindowState.Minimized)
        {
            Hide();
            _uiTimer.Stop();
        }
        else
        {
            _uiTimer.Start();
        }
        UpdateStatusHeader();
    }

    protected override void WndProc(ref Message m)
    {
        _powerMonitor.ProcessWindowMessage(ref m);
        _hotkeyManager.ProcessWindowMessage(ref m);
        base.WndProc(ref m);
    }

    protected override void OnFormClosing(FormClosingEventArgs e)
    {
        if (!_allowExit && e.CloseReason == CloseReason.UserClosing)
        {
            e.Cancel = true;
            MinimizeToTray();
            return;
        }
        base.OnFormClosing(e);
    }

    private void MinimizeToTray()
    {
        _uiTimer.Stop();
        Hide();
        ShowInTaskbar = false;
        ThemeHelper.TrimWorkingSet();
    }

    private void RestoreFromTray()
    {
        ShowInTaskbar = true;
        Show();
        if (WindowState == FormWindowState.Minimized)
            WindowState = FormWindowState.Normal;
        Activate();
        _uiTimer.Start();
        UpdateStatusHeader();
    }

    private async Task ExitApplicationAsync()
    {
        _allowExit = true;
        _uiTimer.Stop();
        _hotkeyManager.Dispose();
        _powerMonitor.Dispose();
        _trayIcon.Visible = false;
        _trayIcon.Dispose();
        await _engine.StopAndTurnOffAsync();
        _engine.Dispose();
        Close();
    }

    private NotifyIcon BuildTrayIcon()
    {
        var menu = new ContextMenuStrip();
        menu.Items.Add($"Open {AppInfo.AppName}", null, (_, _) => RestoreFromTray());
        menu.Items.Add(new ToolStripSeparator());
        menu.Items.Add("Screen Sync", null, (_, _) => SetModeFromTray(LightMode.ScreenSync));
        menu.Items.Add("Static Color", null, (_, _) => SetModeFromTray(LightMode.StaticColor));
        menu.Items.Add("Effects", null, (_, _) => SetModeFromTray(LightMode.Effect));
        menu.Items.Add("Audio Reactive", null, (_, _) => SetModeFromTray(LightMode.AudioReactive));
        menu.Items.Add("Turn Off Lights", null, (_, _) => SetModeFromTray(LightMode.Off));
        menu.Items.Add(new ToolStripSeparator());
        menu.Items.Add("Exit", null, async (_, _) => await ExitApplicationAsync());

        var icon = new NotifyIcon
        {
            Icon = _appIcon,
            Text = $"{AppInfo.NameWithVersion} — Ambient Backlight",
            ContextMenuStrip = menu,
            Visible = true
        };
        icon.DoubleClick += (_, _) => RestoreFromTray();
        return icon;
    }

    private void SetModeFromTray(LightMode mode)
    {
        _engine.UpdateConfig(c => c.Mode = mode);
        BeginInvokeSafe(() =>
        {
            if (mode != LightMode.Off)
                ShowPage(ModeToPage(mode));
            LoadConfigIntoUi();
            UpdateStatusHeader();
        });
    }

    private void BuildLayout()
    {
        // ==================== LEFT SIDEBAR ====================
        var sidebar = new Panel
        {
            Dock = DockStyle.Left,
            Width = 216,
            BackColor = Color.FromArgb(14, 15, 20),
            Padding = new Padding(14, 16, 14, 14)
        };

        var sidebarBorder = new Panel
        {
            Dock = DockStyle.Right,
            Width = 1,
            BackColor = ThemeHelper.BorderSubtle
        };

        // Brand & connection header (Top of sidebar)
        var brandPanel = new Panel { Dock = DockStyle.Top, Height = 58, BackColor = Color.Transparent };
        var brandRow = new FlowLayoutPanel
        {
            Location = new Point(0, 0),
            AutoSize = true,
            WrapContents = false,
            BackColor = Color.Transparent,
            Margin = Padding.Empty,
            Padding = Padding.Empty
        };
        var lblBrand = new Label
        {
            Text = AppInfo.AppName,
            Font = new Font("Segoe UI Semibold", 13.5f),
            ForeColor = ThemeHelper.TextPrimary,
            AutoSize = true,
            Margin = new Padding(2, 0, 6, 0)
        };
        var lblVersion = new Label
        {
            Text = AppInfo.DisplayVersion,
            Font = new Font("Segoe UI Semibold", 8.5f),
            ForeColor = ThemeHelper.TextMuted,
            AutoSize = true,
            Margin = new Padding(0, 7, 0, 0)
        };
        brandRow.Controls.AddRange([lblBrand, lblVersion]);
        _lblConnDot = new Label
        {
            Text = "●",
            Font = new Font("Segoe UI", 9.5f, FontStyle.Bold),
            ForeColor = ThemeHelper.Warning,
            AutoSize = true,
            Location = new Point(2, 30)
        };
        _lblConnText = new Label
        {
            Text = "Searching USB...",
            Font = new Font("Segoe UI", 8.5f),
            ForeColor = ThemeHelper.TextMuted,
            AutoSize = true,
            Location = new Point(18, 31)
        };
        brandPanel.Controls.AddRange([brandRow, _lblConnDot, _lblConnText]);

        // Big Power button
        var powerWrap = new Panel { Dock = DockStyle.Top, Height = 54, Padding = new Padding(0, 4, 0, 10) };
        _btnPower = new ModernPillButton
        {
            Dock = DockStyle.Fill,
            Text = "LIGHTS ON",
            ActiveColor = ThemeHelper.Success,
            IdleColor = Color.FromArgb(30, 34, 46),
            CornerRadius = 10
        };
        _btnPower.Click += (_, _) => _engine.TogglePower();
        powerWrap.Controls.Add(_btnPower);

        // Navigation menu stack
        var navStack = new Panel { Dock = DockStyle.Top, Height = 260, BackColor = Color.Transparent };
        _navSync = CreateNavItem("Screen Sync", () => SwitchModeAndPage(LightMode.ScreenSync, NavPage.ScreenSync));
        _navStatic = CreateNavItem("Static Color", () => SwitchModeAndPage(LightMode.StaticColor, NavPage.StaticColor));
        _navEffect = CreateNavItem("Effects", () => SwitchModeAndPage(LightMode.Effect, NavPage.Effects));
        _navAudio = CreateNavItem("Audio Reactive", () => SwitchModeAndPage(LightMode.AudioReactive, NavPage.Audio));
        _navSettings = CreateNavItem("Settings & Schedule", () => ShowPage(NavPage.Settings));

        // Add in reverse order for Dock.Top
        navStack.Controls.Add(WrapSpacer(_navSettings, 8));
        navStack.Controls.Add(WrapSpacer(_navAudio, 6));
        navStack.Controls.Add(WrapSpacer(_navEffect, 6));
        navStack.Controls.Add(WrapSpacer(_navStatic, 6));
        navStack.Controls.Add(WrapSpacer(_navSync, 6));

        // Bottom stats badge
        var statsCard = new RoundedCard
        {
            Dock = DockStyle.Bottom,
            Height = 62,
            FillColor = Color.FromArgb(20, 22, 30),
            Padding = new Padding(10, 8, 10, 8)
        };
        _lblStats = new Label
        {
            Dock = DockStyle.Fill,
            Text = "RAM: -- MB\nFPS: -- | LEDs: 65",
            ForeColor = ThemeHelper.TextMuted,
            Font = new Font("Segoe UI", 8.3f),
            TextAlign = ContentAlignment.MiddleLeft
        };
        statsCard.Controls.Add(_lblStats);

        sidebar.Controls.Add(statsCard);
        sidebar.Controls.Add(navStack);
        sidebar.Controls.Add(powerWrap);
        sidebar.Controls.Add(brandPanel);

        // ==================== RIGHT FLUID CONTENT AREA ====================
        var mainArea = new Panel
        {
            Dock = DockStyle.Fill,
            BackColor = ThemeHelper.BgWindow,
            Padding = new Padding(18, 16, 18, 16)
        };

        // Top: Live Ambient LED Monitor Preview
        var previewWrap = new Panel { Dock = DockStyle.Top, Height = 168, Padding = new Padding(0, 0, 0, 12) };
        _preview = new LedPreviewControl { Dock = DockStyle.Fill };
        previewWrap.Controls.Add(_preview);

        // Master Brightness Card
        var brightWrap = new Panel { Dock = DockStyle.Top, Height = 64, Padding = new Padding(0, 0, 0, 12) };
        var brightCard = new RoundedCard { Dock = DockStyle.Fill, Padding = new Padding(14, 10, 14, 10) };
        var brightTable = new TableLayoutPanel
        {
            Dock = DockStyle.Fill,
            ColumnCount = 3,
            RowCount = 1,
            BackColor = Color.Transparent
        };
        brightTable.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 96));
        brightTable.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        brightTable.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 52));

        var lblB = new Label
        {
            Text = "Brightness",
            ForeColor = ThemeHelper.TextPrimary,
            Font = new Font("Segoe UI Semibold", 9.5f),
            Dock = DockStyle.Fill,
            TextAlign = ContentAlignment.MiddleLeft
        };
        _trkBrightness = new ModernSlider { Dock = DockStyle.Fill, Minimum = 0, Maximum = 100, Value = 100 };
        _lblBrightnessVal = new Label
        {
            Text = "100%",
            ForeColor = ThemeHelper.TextMuted,
            Font = new Font("Segoe UI Semibold", 9f),
            Dock = DockStyle.Fill,
            TextAlign = ContentAlignment.MiddleRight
        };
        _trkBrightness.ValueChanged += (_, _) =>
        {
            if (_suppressEvents) return;
            _lblBrightnessVal.Text = $"{_trkBrightness.Value}%";
            _engine.UpdateConfig(c => c.Brightness = _trkBrightness.Value);
        };
        brightTable.Controls.Add(lblB, 0, 0);
        brightTable.Controls.Add(_trkBrightness, 1, 0);
        brightTable.Controls.Add(_lblBrightnessVal, 2, 0);
        brightCard.Controls.Add(brightTable);
        brightWrap.Controls.Add(brightCard);

        // Scrollable page host (fills all remaining vertical & horizontal space!)
        _pageHost = new Panel
        {
            Dock = DockStyle.Fill,
            AutoScroll = true,
            BackColor = ThemeHelper.BgWindow
        };

        _pageSync = BuildScreenSyncPage();
        _pageStatic = BuildStaticColorPage();
        _pageEffect = BuildEffectsPage();
        _pageAudio = BuildAudioPage();
        _pageSettings = BuildSettingsPage();

        _pageHost.Controls.AddRange([_pageSync, _pageStatic, _pageEffect, _pageAudio, _pageSettings]);

        mainArea.Controls.Add(_pageHost);
        mainArea.Controls.Add(brightWrap);
        mainArea.Controls.Add(previewWrap);

        Controls.Add(mainArea);
        Controls.Add(sidebarBorder);
        Controls.Add(sidebar);
    }

    private static ModernPillButton CreateNavItem(string text, Action onClick)
    {
        var btn = new ModernPillButton
        {
            Dock = DockStyle.Fill,
            Text = text,
            TextAlign = ContentAlignment.MiddleLeft,
            ShowLeftIndicator = true,
            IdleColor = Color.Transparent,
            CornerRadius = 9
        };
        btn.Click += (_, _) => onClick();
        return btn;
    }

    private static Panel WrapSpacer(Control ctrl, int bottomGap)
    {
        var p = new Panel { Dock = DockStyle.Top, Height = 40 + bottomGap, Padding = new Padding(0, 0, 0, bottomGap), BackColor = Color.Transparent };
        p.Controls.Add(ctrl);
        return p;
    }

    private static Panel CreatePageContainer() => new()
    {
        Dock = DockStyle.Top,
        AutoSize = true,
        AutoSizeMode = AutoSizeMode.GrowAndShrink,
        BackColor = Color.Transparent,
        Visible = false
    };

    private static Panel WrapCard(RoundedCard card, int height, int bottomMargin = 12)
    {
        var wrap = new Panel { Dock = DockStyle.Top, Height = height + bottomMargin, Padding = new Padding(0, 0, 0, bottomMargin), BackColor = Color.Transparent };
        card.Dock = DockStyle.Fill;
        wrap.Controls.Add(card);
        return wrap;
    }

    private static TableLayoutPanel CreateFormGrid(int rows, int leftColWidth = 148, int rightColWidth = 62)
    {
        var t = new TableLayoutPanel
        {
            Dock = DockStyle.Fill,
            ColumnCount = 3,
            RowCount = rows,
            BackColor = Color.Transparent
        };
        t.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, leftColWidth));
        t.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        t.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, rightColWidth));
        for (int i = 0; i < rows; i++)
            t.RowStyles.Add(new RowStyle(SizeType.Percent, 100f / rows));
        return t;
    }

    private void AddModernSliderRow(
        TableLayoutPanel grid, int row, string labelText,
        int min, int max, int val,
        out ModernSlider slider, out Label valLabel, Action<int> onChange,
        Color? fillStart = null, Color? fillEnd = null)
    {
        var lbl = new Label
        {
            Text = labelText,
            ForeColor = ThemeHelper.TextPrimary,
            Font = new Font("Segoe UI", 9.2f),
            Dock = DockStyle.Fill,
            TextAlign = ContentAlignment.MiddleLeft
        };
        slider = new ModernSlider { Dock = DockStyle.Fill, Minimum = min, Maximum = max, Value = val };
        if (fillStart.HasValue) slider.FillStartColor = fillStart.Value;
        if (fillEnd.HasValue) slider.FillEndColor = fillEnd.Value;

        valLabel = new Label
        {
            Text = "",
            ForeColor = ThemeHelper.TextMuted,
            Font = new Font("Segoe UI Semibold", 8.8f),
            Dock = DockStyle.Fill,
            TextAlign = ContentAlignment.MiddleRight
        };

        var sRef = slider;
        slider.ValueChanged += (_, _) =>
        {
            if (_suppressEvents) return;
            onChange(sRef.Value);
        };

        grid.Controls.Add(lbl, 0, row);
        grid.Controls.Add(slider, 1, row);
        grid.Controls.Add(valLabel, 2, row);
    }

    private static void AddToggleRow(TableLayoutPanel grid, int row, string title, string subtitle, out ModernToggle toggle, Action<bool> onChange)
    {
        var textPanel = new Panel { Dock = DockStyle.Fill, BackColor = Color.Transparent };
        var lblTitle = new Label
        {
            Text = title,
            ForeColor = ThemeHelper.TextPrimary,
            Font = new Font("Segoe UI Semibold", 9.2f),
            AutoSize = true,
            Location = new Point(0, 3)
        };
        var lblSub = new Label
        {
            Text = subtitle,
            ForeColor = ThemeHelper.TextMuted,
            Font = new Font("Segoe UI", 8f),
            AutoSize = true,
            Location = new Point(0, 21)
        };
        textPanel.Controls.AddRange([lblTitle, lblSub]);

        toggle = new ModernToggle { Anchor = AnchorStyles.Right };
        var tRef = toggle;
        toggle.CheckedChanged += (_, _) => onChange(tRef.Checked);

        grid.Controls.Add(textPanel, 0, row);
        grid.SetColumnSpan(textPanel, 2);
        grid.Controls.Add(toggle, 2, row);
    }

    // ==================== PAGE 1: SCREEN SYNC ====================
    private Panel BuildScreenSyncPage()
    {
        var page = CreatePageContainer();

        // Card 1: Display & Black Bar Detection
        var topCard = new RoundedCard { Padding = new Padding(16, 12, 16, 12) };
        var topGrid = CreateFormGrid(2, leftColWidth: 148, rightColWidth: 62);

        var lblMon = new Label { Text = "Capture Monitor", ForeColor = ThemeHelper.TextPrimary, Dock = DockStyle.Fill, TextAlign = ContentAlignment.MiddleLeft };
        _cmbMonitor = CreateDarkCombo();
        foreach (var mon in DxgiScreenCapturer.ListMonitors())
            _cmbMonitor.Items.Add(mon);
        _cmbMonitor.SelectedIndexChanged += (_, _) =>
        {
            if (_suppressEvents || _cmbMonitor.SelectedIndex < 0) return;
            _engine.UpdateConfig(c => c.MonitorIndex = _cmbMonitor.SelectedIndex);
        };
        topGrid.Controls.Add(lblMon, 0, 0);
        topGrid.Controls.Add(_cmbMonitor, 1, 0);
        topGrid.SetColumnSpan(_cmbMonitor, 2);

        AddToggleRow(topGrid, 1, "Black Bar Detection (21:9 Movies)", "Automatically crops letterbox black bars for full edge glow", out _tglBlackBars, val =>
        {
            if (_suppressEvents) return;
            _engine.UpdateConfig(c => c.BlackBarDetection = val);
        });
        topCard.Controls.Add(topGrid);

        // Card 2: Performance & Color Tuning Sliders
        var tuneCard = new RoundedCard { Padding = new Padding(16, 14, 16, 14) };
        var tuneGrid = CreateFormGrid(4, leftColWidth: 148, rightColWidth: 66);

        AddModernSliderRow(tuneGrid, 0, "Target FPS", 15, 60, 60, out _trkFps, out _lblFpsVal, v =>
        {
            _lblFpsVal.Text = $"{v} fps";
            _engine.UpdateConfig(c => c.TargetFps = v);
        });
        AddModernSliderRow(tuneGrid, 1, "Responsiveness", 5, 100, 35, out _trkSmooth, out _lblSmoothVal, v =>
        {
            _lblSmoothVal.Text = $"{v}%";
            _engine.UpdateConfig(c => c.Smoothing = v / 100.0);
        });
        AddModernSliderRow(tuneGrid, 2, "Color Saturation", 50, 300, 145, out _trkSat, out _lblSatVal, v =>
        {
            _lblSatVal.Text = $"{v / 100.0:0.00}x";
            _engine.UpdateConfig(c => c.Saturation = v / 100.0);
        });
        AddModernSliderRow(tuneGrid, 3, "LED Gamma Curve", 100, 300, 180, out _trkGamma, out _lblGammaVal, v =>
        {
            _lblGammaVal.Text = $"{v / 100.0:0.00}";
            _engine.UpdateConfig(c => c.Gamma = v / 100.0);
        });
        tuneCard.Controls.Add(tuneGrid);

        page.Controls.Add(WrapCard(tuneCard, 196));
        page.Controls.Add(WrapCard(topCard, 114));
        return page;
    }

    // ==================== PAGE 2: STATIC COLOR ====================
    private Panel BuildStaticColorPage()
    {
        var page = CreatePageContainer();

        // Card 1: Preview + RGB Sliders
        var colorCard = new RoundedCard { Padding = new Padding(16, 14, 16, 14) };
        var topRow = new Panel { Dock = DockStyle.Top, Height = 54, Padding = new Padding(0, 0, 0, 10), BackColor = Color.Transparent };

        _colorPreviewCard = new RoundedCard
        {
            Location = new Point(0, 0),
            Size = new Size(76, 42),
            FillColor = Color.FromArgb(255, 150, 0),
            BorderColor = Color.FromArgb(120, 255, 255, 255),
            CornerRadius = 9,
            Cursor = Cursors.Hand
        };
        _colorPreviewCard.Click += (_, _) => OpenColorPicker();

        var btnPick = new ModernPillButton
        {
            Location = new Point(88, 2),
            Size = new Size(168, 38),
            Text = "Open Color Wheel...",
            CornerRadius = 9
        };
        btnPick.Click += (_, _) => OpenColorPicker();

        _lblHexColor = new Label
        {
            Location = new Point(268, 12),
            AutoSize = true,
            Text = "#FF9600",
            ForeColor = ThemeHelper.TextMuted,
            Font = new Font("Consolas", 10.5f, FontStyle.Bold)
        };
        topRow.Controls.AddRange([_colorPreviewCard, btnPick, _lblHexColor]);

        var rgbGrid = CreateFormGrid(3, leftColWidth: 64, rightColWidth: 46);
        AddModernSliderRow(rgbGrid, 0, "Red", 0, 255, 255, out _trkR, out _lblRVal, _ => ApplyRgbSliders(), Color.FromArgb(220, 38, 38), Color.FromArgb(248, 113, 113));
        AddModernSliderRow(rgbGrid, 1, "Green", 0, 255, 150, out _trkG, out _lblGVal, _ => ApplyRgbSliders(), Color.FromArgb(22, 163, 74), Color.FromArgb(74, 222, 128));
        AddModernSliderRow(rgbGrid, 2, "Blue", 0, 255, 0, out _trkB, out _lblBVal, _ => ApplyRgbSliders(), Color.FromArgb(37, 99, 235), Color.FromArgb(96, 165, 250));

        var rgbHost = new Panel { Dock = DockStyle.Fill, BackColor = Color.Transparent };
        rgbHost.Controls.Add(rgbGrid);
        colorCard.Controls.Add(rgbHost);
        colorCard.Controls.Add(topRow);

        // Card 2: Curated Presets
        var presetCard = new RoundedCard { Padding = new Padding(16, 12, 16, 12) };
        var lblPresets = new Label
        {
            Text = "Ambient Presets",
            Dock = DockStyle.Top,
            Height = 24,
            ForeColor = ThemeHelper.TextPrimary,
            Font = new Font("Segoe UI Semibold", 9.5f)
        };
        var flow = new FlowLayoutPanel
        {
            Dock = DockStyle.Fill,
            WrapContents = true,
            BackColor = Color.Transparent
        };

        (string Name, Color Color)[] presets =
        [
            ("Warm Lamp", Color.FromArgb(255, 175, 85)),
            ("Sunset", Color.FromArgb(255, 95, 20)),
            ("Cyber Cyan", Color.FromArgb(0, 215, 255)),
            ("Sakura", Color.FromArgb(255, 105, 180)),
            ("Neon Violet", Color.FromArgb(155, 65, 255)),
            ("Gaming Red", Color.FromArgb(255, 30, 50)),
            ("Emerald", Color.FromArgb(25, 220, 110)),
            ("Ocean", Color.FromArgb(35, 110, 255)),
            ("Soft Gold", Color.FromArgb(255, 215, 110)),
            ("Daylight", Color.FromArgb(255, 255, 255))
        ];

        foreach (var (name, color) in presets)
        {
            var pill = new ColorSwatchPill { SwatchColor = color, LabelText = name, Margin = new Padding(0, 4, 8, 4) };
            var cCopy = color;
            pill.Click += (_, _) => ApplyStaticColor(cCopy);
            _swatches.Add(pill);
            flow.Controls.Add(pill);
        }
        presetCard.Controls.Add(flow);
        presetCard.Controls.Add(lblPresets);

        page.Controls.Add(WrapCard(presetCard, 158));
        page.Controls.Add(WrapCard(colorCard, 198));
        return page;
    }

    // ==================== PAGE 3: EFFECTS ====================
    private Panel BuildEffectsPage()
    {
        var page = CreatePageContainer();

        // Card 1: 2x3 Visual Effect Cards Grid
        var gridCard = new RoundedCard { Padding = new Padding(16, 14, 16, 14) };
        var table = new TableLayoutPanel
        {
            Dock = DockStyle.Fill,
            ColumnCount = 2,
            RowCount = 3,
            BackColor = Color.Transparent
        };
        table.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 50));
        table.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 50));
        for (int r = 0; r < 3; r++)
            table.RowStyles.Add(new RowStyle(SizeType.Percent, 33.33f));

        (string Name, string Desc, Color Accent)[] effects =
        [
            ("Rainbow Wave", "Smooth flowing full-spectrum gradient", Color.FromArgb(56, 189, 248)),
            ("Breathing", "Calm ambient color fade in & out", Color.FromArgb(168, 85, 247)),
            ("Sunset Glow", "Warm amber & magenta horizon wave", Color.FromArgb(251, 146, 60)),
            ("Cyber Neon", "Electric cyan & hot-pink synth pulse", Color.FromArgb(236, 72, 153)),
            ("Warm Fire", "Cozy flickering candle & fireplace", Color.FromArgb(245, 158, 11)),
            ("Ocean Pulse", "Relaxing deep teal & blue tide", Color.FromArgb(20, 184, 166))
        ];

        for (int i = 0; i < effects.Length; i++)
        {
            int idx = i;
            var (name, desc, acc) = effects[i];
            var btn = new ModernPillButton
            {
                Dock = DockStyle.Fill,
                Text = name,
                Subtitle = desc,
                ActiveColor = acc,
                CornerRadius = 10,
                Margin = new Padding(4)
            };
            btn.Click += (_, _) =>
            {
                _engine.UpdateConfig(c =>
                {
                    c.EffectKind = (CustomEffectKind)idx;
                    c.Mode = LightMode.Effect;
                });
                UpdateEffectCards();
                UpdateSidebarAndPower();
            };
            _effectCards.Add(btn);
            table.Controls.Add(btn, i % 2, i / 2);
        }
        gridCard.Controls.Add(table);

        // Card 2: Speed Slider
        var speedCard = new RoundedCard { Padding = new Padding(16, 12, 16, 12) };
        var speedGrid = CreateFormGrid(1, leftColWidth: 130, rightColWidth: 56);
        AddModernSliderRow(speedGrid, 0, "Animation Speed", 1, 100, 50, out _trkEffectSpeed, out _lblEffectSpeedVal, v =>
        {
            _lblEffectSpeedVal.Text = $"{v}%";
            _engine.UpdateConfig(c => c.EffectSpeed = v);
        });
        speedCard.Controls.Add(speedGrid);

        page.Controls.Add(WrapCard(speedCard, 66));
        page.Controls.Add(WrapCard(gridCard, 224));
        return page;
    }

    // ==================== PAGE 4: AUDIO REACTIVE ====================
    private Panel BuildAudioPage()
    {
        var page = CreatePageContainer();

        var cardsCard = new RoundedCard { Padding = new Padding(16, 14, 16, 14) };
        var table = new TableLayoutPanel
        {
            Dock = DockStyle.Fill,
            ColumnCount = 1,
            RowCount = 3,
            BackColor = Color.Transparent
        };
        table.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
        for (int r = 0; r < 3; r++)
            table.RowStyles.Add(new RowStyle(SizeType.Percent, 33.33f));

        (string Name, string Desc, Color Accent)[] visualizers =
        [
            ("Spectrum Edge (32-Band FFT)", "Maps low, mid, and high frequencies symmetrically across your monitor edges", Color.FromArgb(56, 189, 248)),
            ("Bass Pulse Glow", "Entire ambient strip breathes and flashes cleanly with drum & bass hits", Color.FromArgb(168, 85, 247)),
            ("Symmetric VU Meter", "Dual sound level bars rising from bottom corners toward the top center", Color.FromArgb(34, 197, 94))
        ];

        for (int i = 0; i < visualizers.Length; i++)
        {
            int idx = i;
            var (name, desc, acc) = visualizers[i];
            var btn = new ModernPillButton
            {
                Dock = DockStyle.Fill,
                Text = name,
                Subtitle = desc,
                ActiveColor = acc,
                CornerRadius = 10,
                Margin = new Padding(0, 4, 0, 4)
            };
            btn.Click += (_, _) =>
            {
                _engine.UpdateConfig(c =>
                {
                    c.AudioKind = (AudioVisualizerKind)idx;
                    c.Mode = LightMode.AudioReactive;
                });
                UpdateAudioCards();
                UpdateSidebarAndPower();
            };
            _audioCards.Add(btn);
            table.Controls.Add(btn, 0, i);
        }
        cardsCard.Controls.Add(table);

        var sensCard = new RoundedCard { Padding = new Padding(16, 12, 16, 12) };
        var sensGrid = CreateFormGrid(1, leftColWidth: 130, rightColWidth: 56);
        AddModernSliderRow(sensGrid, 0, "Audio Sensitivity", 50, 500, 180, out _trkAudioSens, out _lblAudioSensVal, v =>
        {
            _lblAudioSensVal.Text = $"{v / 100.0:0.0}x";
            _engine.UpdateConfig(c => c.AudioSensitivity = v / 100.0);
        });
        sensCard.Controls.Add(sensGrid);

        page.Controls.Add(WrapCard(sensCard, 66));
        page.Controls.Add(WrapCard(cardsCard, 218));
        return page;
    }

    // ==================== PAGE 5: SETTINGS & SCHEDULE ====================
    private Panel BuildSettingsPage()
    {
        var page = CreatePageContainer();

        // Card 1: Auto Schedule
        var schedCard = new RoundedCard { Padding = new Padding(16, 12, 16, 12) };
        var schedGrid = CreateFormGrid(2, leftColWidth: 148, rightColWidth: 62);

        AddToggleRow(schedGrid, 0, "Auto Schedule (Daily Timer)", "Automatically turns lights ON at start time and cleanly OFF at end time", out _tglSchedule, _ => SaveScheduleSettings());

        var timePanel = new FlowLayoutPanel { Dock = DockStyle.Fill, BackColor = Color.Transparent, WrapContents = false, Padding = new Padding(0, 6, 0, 0) };
        var lblOn = new Label { Text = "Turn ON:", AutoSize = true, ForeColor = ThemeHelper.TextMuted, Margin = new Padding(0, 5, 6, 0) };
        _dtpSchedStart = CreateTimePicker(19, 0);
        var lblOff = new Label { Text = "Turn OFF:", AutoSize = true, ForeColor = ThemeHelper.TextMuted, Margin = new Padding(18, 5, 6, 0) };
        _dtpSchedEnd = CreateTimePicker(6, 0);
        timePanel.Controls.AddRange([lblOn, _dtpSchedStart, lblOff, _dtpSchedEnd]);

        schedGrid.Controls.Add(timePanel, 0, 1);
        schedGrid.SetColumnSpan(timePanel, 3);
        schedCard.Controls.Add(schedGrid);

        // Card 2: System Automation
        var autoCard = new RoundedCard { Padding = new Padding(16, 12, 16, 12) };
        var autoGrid = CreateFormGrid(4, leftColWidth: 148, rightColWidth: 62);

        AddToggleRow(autoGrid, 0, "Auto Sleep", "Turn off LEDs when PC locks, monitor sleeps, or system suspends", out _tglAutoSleep, val =>
        {
            if (_suppressEvents) return;
            _engine.UpdateConfig(c => c.AutoSleep = val);
        });
        AddToggleRow(autoGrid, 1, "Global Hotkeys", "Ctrl+Alt+L (Power)  •  Ctrl+Alt+S (Screen Sync)  •  Ctrl+Alt+A (Audio)", out _tglHotkeys, val =>
        {
            if (_suppressEvents) return;
            _engine.UpdateConfig(c => c.EnableHotkeys = val);
            _hotkeyManager.Register(Handle, val);
        });
        AddToggleRow(autoGrid, 2, "Run at Windows Startup", "Launch silently in the System Tray when you sign in", out _tglStartup, val =>
        {
            if (_suppressEvents) return;
            StartupManager.SetEnabled(val);
            _engine.UpdateConfig(c => c.RunAtStartup = val);
        });
        AddToggleRow(autoGrid, 3, "Start Minimized to Tray", "Keep window hidden in System Tray even on manual launch", out _tglStartMin, val =>
        {
            if (_suppressEvents) return;
            _engine.UpdateConfig(c => c.StartMinimized = val);
        });
        autoCard.Controls.Add(autoGrid);

        // Card 3: LED Strip Hardware Geometry
        var hwCard = new RoundedCard { Padding = new Padding(16, 12, 16, 12) };
        var hwGrid = CreateFormGrid(3, leftColWidth: 148, rightColWidth: 62);

        var ledPanel = new FlowLayoutPanel { Dock = DockStyle.Fill, BackColor = Color.Transparent, WrapContents = true, Padding = new Padding(0, 4, 0, 0) };
        _numLeft = AddLedInput(ledPanel, "Left", 17);
        _numTop = AddLedInput(ledPanel, "Top", 31);
        _numRight = AddLedInput(ledPanel, "Right", 17);
        _numBottom = AddLedInput(ledPanel, "Bottom", 0);

        var lblWire = new Label { Text = "Order", AutoSize = true, ForeColor = ThemeHelper.TextMuted, Margin = new Padding(10, 5, 4, 0) };
        _cmbWireMap = CreateDarkCombo(width: 68);
        _cmbWireMap.Items.AddRange(["RGB", "RBG", "GRB", "GBR", "BRG", "BGR"]);
        _cmbWireMap.SelectedIndexChanged += (_, _) => SaveHardwareSettings();
        ledPanel.Controls.AddRange([lblWire, _cmbWireMap]);

        hwGrid.Controls.Add(ledPanel, 0, 0);
        hwGrid.SetColumnSpan(ledPanel, 3);

        AddToggleRow(hwGrid, 1, "Counter-Clockwise Strip (CCW)", "ON = Right → Top → Left (standard 27\" 65-LED layout)", out _tglCcw, _ => SaveHardwareSettings());
        AddToggleRow(hwGrid, 2, "USB Power Limiter (Safe 500mA)", "Caps R+G+B sum to 255 to protect standard USB 2.0 ports", out _tglCompression, val =>
        {
            if (_suppressEvents) return;
            _engine.UpdateConfig(c => c.LightCompression = val);
        });
        hwCard.Controls.Add(hwGrid);

        page.Controls.Add(WrapCard(hwCard, 178));
        page.Controls.Add(WrapCard(autoCard, 214));
        page.Controls.Add(WrapCard(schedCard, 114));
        return page;
    }

    private static ComboBox CreateDarkCombo(int width = 0)
    {
        var cmb = new ComboBox
        {
            DropDownStyle = ComboBoxStyle.DropDownList,
            BackColor = ThemeHelper.BgControl,
            ForeColor = ThemeHelper.TextPrimary,
            FlatStyle = FlatStyle.Flat,
            Font = new Font("Segoe UI", 9.2f),
            Anchor = AnchorStyles.Left | AnchorStyles.Right
        };
        if (width > 0) { cmb.Width = width; cmb.Anchor = AnchorStyles.Left; }
        return cmb;
    }

    private NumericUpDown AddLedInput(FlowLayoutPanel parent, string name, int defaultVal)
    {
        var lbl = new Label { Text = name, AutoSize = true, ForeColor = ThemeHelper.TextMuted, Margin = new Padding(0, 5, 4, 0) };
        var num = new NumericUpDown
        {
            Width = 52,
            Minimum = 0,
            Maximum = 150,
            Value = defaultVal,
            BackColor = ThemeHelper.BgControl,
            ForeColor = ThemeHelper.TextPrimary,
            BorderStyle = BorderStyle.FixedSingle,
            Margin = new Padding(0, 2, 10, 0)
        };
        num.ValueChanged += (_, _) => SaveHardwareSettings();
        parent.Controls.AddRange([lbl, num]);
        return num;
    }

    private DateTimePicker CreateTimePicker(int hour, int minute)
    {
        var dtp = new DateTimePicker
        {
            Width = 76,
            Format = DateTimePickerFormat.Custom,
            CustomFormat = "HH:mm",
            ShowUpDown = true,
            Value = DateTime.Today.AddHours(hour).AddMinutes(minute)
        };
        dtp.ValueChanged += (_, _) => SaveScheduleSettings();
        return dtp;
    }

    private void SwitchModeAndPage(LightMode mode, NavPage page)
    {
        _engine.UpdateConfig(c => c.Mode = mode);
        ShowPage(page);
        UpdateSidebarAndPower();
        UpdateStatusHeader();
    }

    private void ShowPage(NavPage page)
    {
        _activePage = page;
        _pageSync.Visible = page == NavPage.ScreenSync;
        _pageStatic.Visible = page == NavPage.StaticColor;
        _pageEffect.Visible = page == NavPage.Effects;
        _pageAudio.Visible = page == NavPage.Audio;
        _pageSettings.Visible = page == NavPage.Settings;
        _pageHost.AutoScrollPosition = Point.Empty;
        UpdateSidebarAndPower();
    }

    private void OpenColorPicker()
    {
        var cfg = _engine.GetConfigSnapshot();
        using var dlg = new ColorDialog
        {
            FullOpen = true,
            Color = Color.FromArgb(cfg.StaticR, cfg.StaticG, cfg.StaticB)
        };
        if (dlg.ShowDialog(this) == DialogResult.OK)
            ApplyStaticColor(dlg.Color);
    }

    private void ApplyRgbSliders()
    {
        var c = Color.FromArgb(_trkR.Value, _trkG.Value, _trkB.Value);
        ApplyStaticColor(c, fromSliders: true);
    }

    private void ApplyStaticColor(Color c, bool fromSliders = false)
    {
        _colorPreviewCard.FillColor = c;
        _colorPreviewCard.Invalidate();
        _lblHexColor.Text = $"#{c.R:X2}{c.G:X2}{c.B:X2}";
        _lblRVal.Text = c.R.ToString();
        _lblGVal.Text = c.G.ToString();
        _lblBVal.Text = c.B.ToString();

        if (!fromSliders)
        {
            _suppressEvents = true;
            _trkR.Value = c.R;
            _trkG.Value = c.G;
            _trkB.Value = c.B;
            _suppressEvents = false;
        }

        foreach (var sw in _swatches)
            sw.Selected = sw.SwatchColor.ToArgb() == c.ToArgb();

        _engine.UpdateConfig(cfg =>
        {
            cfg.StaticR = c.R;
            cfg.StaticG = c.G;
            cfg.StaticB = c.B;
            cfg.Mode = LightMode.StaticColor;
        });
        UpdateSidebarAndPower();
    }

    private void SaveHardwareSettings()
    {
        if (_suppressEvents) return;
        _engine.UpdateConfig(c =>
        {
            c.LeftLeds = (int)_numLeft.Value;
            c.TopLeds = (int)_numTop.Value;
            c.RightLeds = (int)_numRight.Value;
            c.BottomLeds = (int)_numBottom.Value;
            c.WireMap = _cmbWireMap.SelectedItem?.ToString() ?? "RGB";
            c.CounterClockwise = _tglCcw.Checked;
        });
    }

    private void SaveScheduleSettings()
    {
        if (_suppressEvents) return;
        _engine.UpdateConfig(c =>
        {
            c.ScheduleEnabled = _tglSchedule.Checked;
            c.ScheduleStartHour = _dtpSchedStart.Value.Hour;
            c.ScheduleStartMinute = _dtpSchedStart.Value.Minute;
            c.ScheduleEndHour = _dtpSchedEnd.Value.Hour;
            c.ScheduleEndMinute = _dtpSchedEnd.Value.Minute;
        }, save: true, resetScheduleCheck: true);
        UpdateSidebarAndPower();
    }

    private void LoadConfigIntoUi()
    {
        _suppressEvents = true;
        try
        {
            var cfg = _engine.GetConfigSnapshot();
            _trkBrightness.Value = Math.Clamp(cfg.Brightness, 0, 100);
            _lblBrightnessVal.Text = $"{cfg.Brightness}%";

            if (_cmbMonitor.Items.Count > 0)
                _cmbMonitor.SelectedIndex = Math.Clamp(cfg.MonitorIndex, 0, _cmbMonitor.Items.Count - 1);

            _tglBlackBars.Checked = cfg.BlackBarDetection;
            _trkFps.Value = Math.Clamp(cfg.TargetFps, 15, 60);
            _lblFpsVal.Text = $"{_trkFps.Value} fps";

            _trkSmooth.Value = Math.Clamp((int)Math.Round(cfg.Smoothing * 100), 5, 100);
            _lblSmoothVal.Text = $"{_trkSmooth.Value}%";

            _trkSat.Value = Math.Clamp((int)Math.Round(cfg.Saturation * 100), 50, 300);
            _lblSatVal.Text = $"{cfg.Saturation:0.00}x";

            _trkGamma.Value = Math.Clamp((int)Math.Round(cfg.Gamma * 100), 100, 300);
            _lblGammaVal.Text = $"{cfg.Gamma:0.00}";

            var sc = Color.FromArgb(cfg.StaticR, cfg.StaticG, cfg.StaticB);
            _colorPreviewCard.FillColor = sc;
            _colorPreviewCard.Invalidate();
            _lblHexColor.Text = $"#{sc.R:X2}{sc.G:X2}{sc.B:X2}";
            _trkR.Value = sc.R; _lblRVal.Text = sc.R.ToString();
            _trkG.Value = sc.G; _lblGVal.Text = sc.G.ToString();
            _trkB.Value = sc.B; _lblBVal.Text = sc.B.ToString();
            foreach (var sw in _swatches)
                sw.Selected = sw.SwatchColor.ToArgb() == sc.ToArgb();

            _trkEffectSpeed.Value = Math.Clamp(cfg.EffectSpeed, 1, 100);
            _lblEffectSpeedVal.Text = $"{cfg.EffectSpeed}%";
            UpdateEffectCards();

            _trkAudioSens.Value = Math.Clamp((int)Math.Round(cfg.AudioSensitivity * 100), 50, 500);
            _lblAudioSensVal.Text = $"{cfg.AudioSensitivity:0.0}x";
            UpdateAudioCards();

            _numLeft.Value = Math.Clamp(cfg.LeftLeds, 0, 150);
            _numTop.Value = Math.Clamp(cfg.TopLeds, 0, 150);
            _numRight.Value = Math.Clamp(cfg.RightLeds, 0, 150);
            _numBottom.Value = Math.Clamp(cfg.BottomLeds, 0, 150);

            int wireIdx = _cmbWireMap.Items.IndexOf(cfg.WireMap);
            _cmbWireMap.SelectedIndex = wireIdx >= 0 ? wireIdx : 0;
            _tglCcw.Checked = cfg.CounterClockwise;
            _tglCompression.Checked = cfg.LightCompression;
            _tglAutoSleep.Checked = cfg.AutoSleep;
            _tglHotkeys.Checked = cfg.EnableHotkeys;
            _tglStartup.Checked = StartupManager.IsEnabled();
            _tglStartMin.Checked = cfg.StartMinimized;

            _tglSchedule.Checked = cfg.ScheduleEnabled;
            _dtpSchedStart.Value = DateTime.Today.AddHours(Math.Clamp(cfg.ScheduleStartHour, 0, 23)).AddMinutes(Math.Clamp(cfg.ScheduleStartMinute, 0, 59));
            _dtpSchedEnd.Value = DateTime.Today.AddHours(Math.Clamp(cfg.ScheduleEndHour, 0, 23)).AddMinutes(Math.Clamp(cfg.ScheduleEndMinute, 0, 59));

            UpdateSidebarAndPower();
        }
        finally
        {
            _suppressEvents = false;
        }
    }

    private void UpdateEffectCards()
    {
        int selected = (int)_engine.GetConfigSnapshot().EffectKind;
        for (int i = 0; i < _effectCards.Count; i++)
            _effectCards[i].Active = i == selected;
    }

    private void UpdateAudioCards()
    {
        int selected = (int)_engine.GetConfigSnapshot().AudioKind;
        for (int i = 0; i < _audioCards.Count; i++)
            _audioCards[i].Active = i == selected;
    }

    private void UpdateSidebarAndPower()
    {
        var cfg = _engine.GetConfigSnapshot();
        bool isOn = cfg.Mode != LightMode.Off && !_engine.IsScheduleOff;

        _btnPower.Active = isOn;
        _btnPower.Text = isOn ? "●  LIGHTS ON" : "○  LIGHTS OFF";

        _navSync.Active = _activePage == NavPage.ScreenSync;
        _navStatic.Active = _activePage == NavPage.StaticColor;
        _navEffect.Active = _activePage == NavPage.Effects;
        _navAudio.Active = _activePage == NavPage.Audio;
        _navSettings.Active = _activePage == NavPage.Settings;
    }

    private void UpdateStatusHeader()
    {
        if (_engine.Device.IsConnected)
        {
            var info = _engine.Device.Info;
            _lblConnDot.ForeColor = ThemeHelper.Success;
            _lblConnText.Text = info != null ? $"Connected • FW {info.FirmwareVersion}" : "Connected • USB HID";
            _lblConnText.ForeColor = ThemeHelper.TextPrimary;
        }
        else
        {
            _lblConnDot.ForeColor = ThemeHelper.Warning;
            _lblConnText.Text = "Searching USB HID...";
            _lblConnText.ForeColor = ThemeHelper.TextMuted;
        }
        UpdateSidebarAndPower();
    }

    private void RefreshLivePreview()
    {
        if (!Visible) return;

        var cfg = _engine.GetConfigSnapshot();
        var colors = _engine.CopyPreviewColors();

        string title;
        string sub = $"{cfg.TotalLeds} LEDs";
        if (_engine.IsSleeping)
        {
            title = "SLEEPING";
            sub = "Auto Sleep active";
        }
        else if (_engine.IsScheduleOff)
        {
            title = "SCHEDULE OFF";
            sub = $"Next ON at {cfg.ScheduleStartHour:00}:{cfg.ScheduleStartMinute:00} (click LIGHTS ON to override)";
        }
        else
        {
            title = cfg.Mode switch
            {
                LightMode.ScreenSync => $"SCREEN SYNC ({(_engine.UsingDxgi ? "DXGI" : "GDI")})",
                LightMode.StaticColor => $"STATIC #{cfg.StaticR:X2}{cfg.StaticG:X2}{cfg.StaticB:X2}",
                LightMode.Effect => $"EFFECT • {cfg.EffectKind}",
                LightMode.AudioReactive => $"AUDIO • {cfg.AudioKind}",
                _ => "LIGHTS OFF"
            };
            if (cfg.ScheduleEnabled)
                sub += $" • Schedule {cfg.ScheduleStartHour:00}:{cfg.ScheduleStartMinute:00}–{cfg.ScheduleEndHour:00}:{cfg.ScheduleEndMinute:00}";
        }

        _preview.UpdateFrame(colors, cfg, title, sub);

        double ramMb = Process.GetCurrentProcess().WorkingSet64 / (1024.0 * 1024.0);
        _lblStats.Text = $"RAM: {ramMb:0.0} MB\nFPS: {_engine.CurrentFps:0.0}  •  {cfg.TotalLeds} LEDs";
    }

    private void BeginInvokeSafe(Action action)
    {
        if (!IsHandleCreated || IsDisposed) return;
        try { BeginInvoke(action); } catch { }
    }
}
