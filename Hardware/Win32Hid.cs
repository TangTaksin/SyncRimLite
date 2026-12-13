using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;

namespace SyncRimLite.Hardware;

public sealed record HidDeviceCandidate(string DevicePath, ushort VendorId, ushort ProductId, int OutputReportLength, int InputReportLength);

public static class Win32Hid
{
    public const ushort SyncLightVid = 0x1A86; // 6790
    public const ushort SyncLightPid = 0xFE07; // 65031

    private const uint DIGCF_PRESENT = 0x00000002;
    private const uint DIGCF_DEVICEINTERFACE = 0x00000010;
    private const uint GENERIC_READ = 0x80000000;
    private const uint GENERIC_WRITE = 0x40000000;
    private const uint FILE_SHARE_READ = 0x00000001;
    private const uint FILE_SHARE_WRITE = 0x00000002;
    private const uint OPEN_EXISTING = 3;
    private const uint FILE_FLAG_OVERLAPPED = 0x40000000;

    [StructLayout(LayoutKind.Sequential)]
    private struct SP_DEVICE_INTERFACE_DATA
    {
        public uint cbSize;
        public Guid InterfaceClassGuid;
        public uint Flags;
        public nint Reserved;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct HIDD_ATTRIBUTES
    {
        public int Size;
        public ushort VendorID;
        public ushort ProductID;
        public ushort VersionNumber;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct HIDP_CAPS
    {
        public ushort Usage;
        public ushort UsagePage;
        public ushort InputReportByteLength;
        public ushort OutputReportByteLength;
        public ushort FeatureReportByteLength;
        [MarshalAs(UnmanagedType.ByValArray, SizeConst = 17)]
        public ushort[] Reserved;
        public ushort NumberLinkCollectionNodes;
        public ushort NumberInputButtonCaps;
        public ushort NumberInputValueCaps;
        public ushort NumberInputDataIndices;
        public ushort NumberOutputButtonCaps;
        public ushort NumberOutputValueCaps;
        public ushort NumberOutputDataIndices;
        public ushort NumberFeatureButtonCaps;
        public ushort NumberFeatureValueCaps;
        public ushort NumberFeatureDataIndices;
    }

    [DllImport("hid.dll", SetLastError = true)]
    private static extern void HidD_GetHidGuid(out Guid hidGuid);

    [DllImport("hid.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool HidD_GetAttributes(SafeFileHandle hidDeviceObject, ref HIDD_ATTRIBUTES attributes);

    [DllImport("hid.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool HidD_GetPreparsedData(SafeFileHandle hidDeviceObject, out nint preparsedData);

    [DllImport("hid.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool HidD_FreePreparsedData(nint preparsedData);

    [DllImport("hid.dll", SetLastError = true)]
    private static extern int HidP_GetCaps(nint preparsedData, out HIDP_CAPS capabilities);

    [DllImport("setupapi.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    private static extern nint SetupDiGetClassDevs(
        ref Guid classGuid, string? enumerator, nint hwndParent, uint flags);

    [DllImport("setupapi.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool SetupDiEnumDeviceInterfaces(
        nint deviceInfoSet, nint deviceInfoData, ref Guid interfaceClassGuid,
        uint memberIndex, ref SP_DEVICE_INTERFACE_DATA deviceInterfaceData);

    [DllImport("setupapi.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool SetupDiGetDeviceInterfaceDetail(
        nint deviceInfoSet, ref SP_DEVICE_INTERFACE_DATA deviceInterfaceData,
        nint deviceInterfaceDetailData, uint deviceInterfaceDetailDataSize,
        out uint requiredSize, nint deviceInfoData);

    [DllImport("setupapi.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool SetupDiDestroyDeviceInfoList(nint deviceInfoSet);

    [DllImport("kernel32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    private static extern SafeFileHandle CreateFile(
        string lpFileName, uint dwDesiredAccess, uint dwShareMode,
        nint lpSecurityAttributes, uint dwCreationDisposition,
        uint dwFlagsAndAttributes, nint hTemplateFile);

    public static List<HidDeviceCandidate> EnumerateSyncLightDevices()
    {
        var results = new List<HidDeviceCandidate>();
        HidD_GetHidGuid(out Guid hidGuid);

        nint infoSet = SetupDiGetClassDevs(ref hidGuid, null, nint.Zero, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE);
        if (infoSet == nint.Zero || infoSet == new nint(-1))
            return results;

        try
        {
            uint index = 0;
            var ifData = new SP_DEVICE_INTERFACE_DATA
            {
                cbSize = (uint)Marshal.SizeOf<SP_DEVICE_INTERFACE_DATA>()
            };

            while (SetupDiEnumDeviceInterfaces(infoSet, nint.Zero, ref hidGuid, index, ref ifData))
            {
                index++;
                SetupDiGetDeviceInterfaceDetail(infoSet, ref ifData, nint.Zero, 0, out uint requiredSize, nint.Zero);
                if (requiredSize == 0) continue;

                nint detailPtr = Marshal.AllocHGlobal((int)requiredSize);
                try
                {
                    int cbSize = nint.Size == 8 ? 8 : 6;
                    Marshal.WriteInt32(detailPtr, cbSize);

                    if (!SetupDiGetDeviceInterfaceDetail(infoSet, ref ifData, detailPtr, requiredSize, out _, nint.Zero))
                        continue;

                    string? path = Marshal.PtrToStringUni(detailPtr + 4);
                    if (string.IsNullOrWhiteSpace(path)) continue;

                    // Quick pre-filter: match VID_1A86 & PID_FE07 & MI_00 (interface 0 = vendor HID, skip MI_01 keyboard)
                    if (!path.Contains("vid_1a86", StringComparison.OrdinalIgnoreCase) ||
                        !path.Contains("pid_fe07", StringComparison.OrdinalIgnoreCase) ||
                        path.Contains("mi_01", StringComparison.OrdinalIgnoreCase))
                    {
                        continue;
                    }

                    using var handle = CreateFile(
                        path, 0, FILE_SHARE_READ | FILE_SHARE_WRITE,
                        nint.Zero, OPEN_EXISTING, 0, nint.Zero);

                    if (handle.IsInvalid) continue;

                    var attrs = new HIDD_ATTRIBUTES { Size = Marshal.SizeOf<HIDD_ATTRIBUTES>() };
                    if (!HidD_GetAttributes(handle, ref attrs)) continue;
                    if (attrs.VendorID != SyncLightVid || attrs.ProductID != SyncLightPid) continue;

                    int outLen = 65;
                    int inLen = 65;
                    if (HidD_GetPreparsedData(handle, out nint ppd))
                    {
                        try
                        {
                            if (HidP_GetCaps(ppd, out HIDP_CAPS caps) >= 0)
                            {
                                if (caps.OutputReportByteLength > 0) outLen = caps.OutputReportByteLength;
                                if (caps.InputReportByteLength > 0) inLen = caps.InputReportByteLength;
                            }
                        }
                        finally
                        {
                            HidD_FreePreparsedData(ppd);
                        }
                    }

                    results.Add(new HidDeviceCandidate(path, attrs.VendorID, attrs.ProductID, outLen, inLen));
                }
                finally
                {
                    Marshal.FreeHGlobal(detailPtr);
                }
            }
        }
        finally
        {
            SetupDiDestroyDeviceInfoList(infoSet);
        }

        return results;
    }

    public static SafeFileHandle OpenDeviceOverlapped(string devicePath)
    {
        return CreateFile(
            devicePath,
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            nint.Zero,
            OPEN_EXISTING,
            FILE_FLAG_OVERLAPPED,
            nint.Zero);
    }
}
