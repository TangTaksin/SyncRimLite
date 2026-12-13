using System.Runtime.InteropServices;

namespace SyncRimLite.SystemIntegration;

public sealed class GlobalHotkeyManager : IDisposable
{
    public const int WM_HOTKEY = 0x0312;

    private const uint MOD_ALT = 0x0001;
    private const uint MOD_CONTROL = 0x0002;
    private const uint MOD_NOREPEAT = 0x4000;

    private const int IdTogglePower = 9001;
    private const int IdToggleScreenSync = 9002;
    private const int IdToggleAudio = 9003;

    [DllImport("user32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool RegisterHotKey(nint hWnd, int id, uint fsModifiers, uint vk);

    [DllImport("user32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool UnregisterHotKey(nint hWnd, int id);

    private nint _hwnd;
    private bool _registered;

    public event Action? TogglePowerPressed;
    public event Action? ToggleScreenSyncPressed;
    public event Action? ToggleAudioPressed;

    public void Register(nint hwnd, bool enabled)
    {
        Unregister();
        _hwnd = hwnd;
        if (!enabled || hwnd == nint.Zero) return;

        uint mods = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;
        RegisterHotKey(hwnd, IdTogglePower, mods, (uint)Keys.L);      // Ctrl+Alt+L
        RegisterHotKey(hwnd, IdToggleScreenSync, mods, (uint)Keys.S); // Ctrl+Alt+S
        RegisterHotKey(hwnd, IdToggleAudio, mods, (uint)Keys.A);      // Ctrl+Alt+A
        _registered = true;
    }

    public void Unregister()
    {
        if (!_registered || _hwnd == nint.Zero) return;
        UnregisterHotKey(_hwnd, IdTogglePower);
        UnregisterHotKey(_hwnd, IdToggleScreenSync);
        UnregisterHotKey(_hwnd, IdToggleAudio);
        _registered = false;
    }

    public void ProcessWindowMessage(ref Message m)
    {
        if (m.Msg != WM_HOTKEY) return;
        int id = (int)m.WParam;
        if (id == IdTogglePower) TogglePowerPressed?.Invoke();
        else if (id == IdToggleScreenSync) ToggleScreenSyncPressed?.Invoke();
        else if (id == IdToggleAudio) ToggleAudioPressed?.Invoke();
    }

    public void Dispose() => Unregister();
}
