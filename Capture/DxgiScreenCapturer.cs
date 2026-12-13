using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using SharpGen.Runtime;
using Vortice.Direct3D;
using Vortice.Direct3D11;
using Vortice.DXGI;
using MapFlags = Vortice.Direct3D11.MapFlags;

namespace SyncRimLite.Capture;

public enum CaptureFrameResult
{
    NewFrame,
    NoChange,
    Failed
}

public unsafe delegate void FrameProcessCallback(byte* bgraData, int width, int height, int rowPitch);

public sealed class DxgiScreenCapturer : IDisposable
{
    private ID3D11Device? _device;
    private ID3D11DeviceContext? _context;
    private IDXGIOutputDuplication? _duplication;
    private ID3D11Texture2D? _stagingTexture;
    private int _width;
    private int _height;
    private int _activeMonitorIndex = -1;
    private bool _dxgiAvailable;

    // GDI fallback buffer (only allocated if DXGI fails)
    private Bitmap? _gdiBitmap;
    private Graphics? _gdiGraphics;

    public bool UsingDxgi => _dxgiAvailable;

    public static List<string> ListMonitors()
    {
        var list = new List<string>();
        var screens = Screen.AllScreens;
        for (int i = 0; i < screens.Length; i++)
        {
            var s = screens[i];
            string primary = s.Primary ? " [Primary]" : "";
            list.Add($"Display {i + 1}: {s.Bounds.Width}x{s.Bounds.Height}{primary}");
        }
        return list;
    }

    public void EnsureInitialized(int monitorIndex)
    {
        if (_dxgiAvailable && _activeMonitorIndex == monitorIndex && _duplication != null && _stagingTexture != null)
            return;

        ReleaseDxgi();
        _activeMonitorIndex = monitorIndex;

        try
        {
            using IDXGIFactory1 factory = DXGI.CreateDXGIFactory1<IDXGIFactory1>();

            int globalOutputIdx = 0;
            IDXGIAdapter1? chosenAdapter = null;
            IDXGIOutput? chosenOutput = null;

            for (uint a = 0; factory.EnumAdapters1(a, out IDXGIAdapter1 adapter).Success; a++)
            {
                bool keepAdapter = false;
                for (uint o = 0; adapter.EnumOutputs(o, out IDXGIOutput output).Success; o++)
                {
                    if (globalOutputIdx == monitorIndex)
                    {
                        chosenAdapter = adapter;
                        chosenOutput = output;
                        keepAdapter = true;
                        break;
                    }
                    output.Dispose();
                    globalOutputIdx++;
                }

                if (keepAdapter) break;
                adapter.Dispose();
            }

            if (chosenAdapter == null || chosenOutput == null)
            {
                // Fallback to monitor 0 if requested index not found
                if (monitorIndex != 0)
                {
                    EnsureInitialized(0);
                    return;
                }
                _dxgiAvailable = false;
                return;
            }

            try
            {
                var desc = chosenOutput.Description;
                _width = desc.DesktopCoordinates.Right - desc.DesktopCoordinates.Left;
                _height = desc.DesktopCoordinates.Bottom - desc.DesktopCoordinates.Top;

                var createRes = D3D11.D3D11CreateDevice(
                    chosenAdapter,
                    DriverType.Unknown,
                    DeviceCreationFlags.BgraSupport,
                    Array.Empty<FeatureLevel>(),
                    out _device,
                    out _context);

                if (createRes.Failure || _device == null || _context == null)
                {
                    ReleaseDxgi();
                    return;
                }

                using IDXGIOutput1 output1 = chosenOutput.QueryInterface<IDXGIOutput1>();
                _duplication = output1.DuplicateOutput(_device);

                var texDesc = new Texture2DDescription
                {
                    Width = (uint)_width,
                    Height = (uint)_height,
                    MipLevels = 1,
                    ArraySize = 1,
                    Format = Format.B8G8R8A8_UNorm,
                    SampleDescription = new SampleDescription(1, 0),
                    Usage = ResourceUsage.Staging,
                    BindFlags = BindFlags.None,
                    CPUAccessFlags = CpuAccessFlags.Read,
                    MiscFlags = ResourceOptionFlags.None
                };

                _stagingTexture = _device.CreateTexture2D(texDesc);
                _dxgiAvailable = true;
            }
            finally
            {
                chosenOutput.Dispose();
                chosenAdapter.Dispose();
            }
        }
        catch
        {
            ReleaseDxgi();
        }
    }

    public unsafe CaptureFrameResult CaptureAndProcess(int monitorIndex, int timeoutMs, FrameProcessCallback process)
    {
        EnsureInitialized(monitorIndex);

        if (_dxgiAvailable && _duplication != null && _context != null && _stagingTexture != null)
        {
            IDXGIResource? desktopResource = null;
            bool frameAcquired = false;
            try
            {
                Result res = _duplication.AcquireNextFrame((uint)timeoutMs, out OutduplFrameInfo _, out desktopResource);
                if (res == Vortice.DXGI.ResultCode.WaitTimeout)
                {
                    return CaptureFrameResult.NoChange;
                }

                if (res == Vortice.DXGI.ResultCode.AccessLost || res.Failure || desktopResource == null)
                {
                    ReleaseDxgi();
                    return CaptureFrameResult.Failed;
                }

                frameAcquired = true;
                using ID3D11Texture2D frameTex = desktopResource.QueryInterface<ID3D11Texture2D>();
                _context.CopyResource(_stagingTexture, frameTex);

                MappedSubresource mapped = _context.Map(_stagingTexture, 0, MapMode.Read, MapFlags.None);
                try
                {
                    process((byte*)mapped.DataPointer, _width, _height, (int)mapped.RowPitch);
                }
                finally
                {
                    _context.Unmap(_stagingTexture, 0);
                }

                return CaptureFrameResult.NewFrame;
            }
            catch
            {
                ReleaseDxgi();
                return CaptureFrameResult.Failed;
            }
            finally
            {
                desktopResource?.Dispose();
                if (frameAcquired && _duplication != null)
                {
                    try { _duplication.ReleaseFrame(); } catch { }
                }
            }
        }

        // GDI Fallback (works even when DXGI cannot duplicate, e.g., UAC/RDP)
        return CaptureWithGdi(monitorIndex, process);
    }

    private unsafe CaptureFrameResult CaptureWithGdi(int monitorIndex, FrameProcessCallback process)
    {
        try
        {
            var screens = Screen.AllScreens;
            var screen = screens[Math.Clamp(monitorIndex, 0, screens.Length - 1)];
            var bounds = screen.Bounds;

            if (_gdiBitmap == null || _gdiBitmap.Width != bounds.Width || _gdiBitmap.Height != bounds.Height)
            {
                _gdiGraphics?.Dispose();
                _gdiBitmap?.Dispose();
                _gdiBitmap = new Bitmap(bounds.Width, bounds.Height, PixelFormat.Format32bppArgb);
                _gdiGraphics = Graphics.FromImage(_gdiBitmap);
            }

            _gdiGraphics!.CopyFromScreen(bounds.Location, Point.Empty, bounds.Size, CopyPixelOperation.SourceCopy);
            var data = _gdiBitmap.LockBits(
                new Rectangle(0, 0, bounds.Width, bounds.Height),
                ImageLockMode.ReadOnly,
                PixelFormat.Format32bppArgb);
            try
            {
                process((byte*)data.Scan0, bounds.Width, bounds.Height, data.Stride);
            }
            finally
            {
                _gdiBitmap.UnlockBits(data);
            }
            return CaptureFrameResult.NewFrame;
        }
        catch
        {
            return CaptureFrameResult.Failed;
        }
    }

    public void ReleaseDxgi()
    {
        _dxgiAvailable = false;
        try { _stagingTexture?.Dispose(); } catch { }
        try { _duplication?.Dispose(); } catch { }
        try { _context?.Dispose(); } catch { }
        try { _device?.Dispose(); } catch { }
        _stagingTexture = null;
        _duplication = null;
        _context = null;
        _device = null;
    }

    public void Dispose()
    {
        ReleaseDxgi();
        _gdiGraphics?.Dispose();
        _gdiBitmap?.Dispose();
        _gdiGraphics = null;
        _gdiBitmap = null;
    }
}
