using System.Runtime.InteropServices;
using Microsoft.Win32;

namespace SyncRimLite.SystemIntegration;

public sealed class PowerAndSessionMonitor : IDisposable
{
    public const int WM_POWERBROADCAST = 0x0218;
    private const int PBT_POWERSETTINGCHANGE = 0x8013;
    private static readonly Guid GUID_CONSOLE_DISPLAY_STATE = new("6FE69556-704A-47A0-8F24-C28D936FDA47");

    [StructLayout(LayoutKind.Sequential)]
    private struct POWERBROADCAST_SETTING
    {
        public Guid PowerSetting;
        public uint DataLength;
        public byte Data;
    }

    [DllImport("user32.dll", SetLastError = true)]
    private static extern nint RegisterPowerSettingNotification(nint hRecipient, ref Guid powerSettingGuid, uint flags);

    [DllImport("user32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool UnregisterPowerSettingNotification(nint handle);

    private nint _displayNotifyHandle;
    private bool _sessionLocked;
    private bool _displayOff;
    private bool _systemSuspended;

    public event Action<bool>? SleepStateChanged;

    public void Attach(nint windowHandle)
    {
        Guid guid = GUID_CONSOLE_DISPLAY_STATE;
        _displayNotifyHandle = RegisterPowerSettingNotification(windowHandle, ref guid, 0);

        SystemEvents.SessionSwitch += OnSessionSwitch;
        SystemEvents.PowerModeChanged += OnPowerModeChanged;
    }

    public void ProcessWindowMessage(ref Message m)
    {
        if (m.Msg == WM_POWERBROADCAST && (int)m.WParam == PBT_POWERSETTINGCHANGE && m.LParam != nint.Zero)
        {
            var setting = Marshal.PtrToStructure<POWERBROADCAST_SETTING>(m.LParam);
            if (setting.PowerSetting == GUID_CONSOLE_DISPLAY_STATE)
            {
                // 0 = Monitor Off, 1 = Monitor On, 2 = Monitor Dimmed
                _displayOff = setting.Data == 0;
                EmitState();
            }
        }
    }

    private void OnSessionSwitch(object sender, SessionSwitchEventArgs e)
    {
        if (e.Reason == SessionSwitchReason.SessionLock)
        {
            _sessionLocked = true;
            EmitState();
        }
        else if (e.Reason == SessionSwitchReason.SessionUnlock)
        {
            _sessionLocked = false;
            EmitState();
        }
    }

    private void OnPowerModeChanged(object sender, PowerModeChangedEventArgs e)
    {
        if (e.Mode == PowerModes.Suspend)
        {
            _systemSuspended = true;
            EmitState();
        }
        else if (e.Mode == PowerModes.Resume)
        {
            _systemSuspended = false;
            _displayOff = false;
            EmitState();
        }
    }

    private void EmitState()
    {
        SleepStateChanged?.Invoke(_sessionLocked || _displayOff || _systemSuspended);
    }

    public void Dispose()
    {
        SystemEvents.SessionSwitch -= OnSessionSwitch;
        SystemEvents.PowerModeChanged -= OnPowerModeChanged;
        if (_displayNotifyHandle != nint.Zero)
        {
            UnregisterPowerSettingNotification(_displayNotifyHandle);
            _displayNotifyHandle = nint.Zero;
        }
    }
}
