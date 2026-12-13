using SyncRimLite.Models;

namespace SyncRimLite.Capture;

public sealed class ScreenColorProcessor
{
    private double[] _emaR = new double[254];
    private double[] _emaG = new double[254];
    private double[] _emaB = new double[254];
    private bool _emaInitialized;

    private double _lastGamma = -1;
    private readonly byte[] _gammaLut = new byte[256];

    // Smooth black-bar offsets (in pixels) to prevent jitter on dark movie scenes
    private double _barTop;
    private double _barBottom;
    private double _barLeft;
    private double _barRight;

    public void ResetSmoothing()
    {
        _emaInitialized = false;
        _barTop = _barBottom = _barLeft = _barRight = 0;
    }

    private void EnsureGammaLut(double gamma)
    {
        if (Math.Abs(_lastGamma - gamma) < 0.001) return;
        _lastGamma = gamma;
        for (int i = 0; i < 256; i++)
        {
            double norm = i / 255.0;
            _gammaLut[i] = (byte)Math.Clamp(Math.Round(Math.Pow(norm, gamma) * 255.0), 0, 255);
        }
    }

    public unsafe void SampleScreenToLeds(
        byte* bgra,
        int width,
        int height,
        int rowPitch,
        AppConfig cfg,
        Span<RgbColor> rawTargetOut)
    {
        int topMargin = 0, bottomMargin = 0, leftMargin = 0, rightMargin = 0;

        if (cfg.BlackBarDetection)
        {
            DetectBlackBars(bgra, width, height, rowPitch, cfg.BlackThreshold,
                out int detTop, out int detBottom, out int detLeft, out int detRight);

            // Smooth margin transition so dark flashes don't jump
            const double barAlpha = 0.2;
            _barTop += (detTop - _barTop) * barAlpha;
            _barBottom += (detBottom - _barBottom) * barAlpha;
            _barLeft += (detLeft - _barLeft) * barAlpha;
            _barRight += (detRight - _barRight) * barAlpha;

            topMargin = (int)_barTop;
            bottomMargin = (int)_barBottom;
            leftMargin = (int)_barLeft;
            rightMargin = (int)_barRight;
        }
        else
        {
            _barTop = _barBottom = _barLeft = _barRight = 0;
        }

        int activeLeft = Math.Clamp(leftMargin, 0, width / 3);
        int activeRight = Math.Clamp(width - rightMargin, width * 2 / 3, width);
        int activeTop = Math.Clamp(topMargin, 0, height / 3);
        int activeBottom = Math.Clamp(height - bottomMargin, height * 2 / 3, height);

        int activeW = Math.Max(16, activeRight - activeLeft);
        int activeH = Math.Max(16, activeBottom - activeTop);

        double depthFrac = Math.Clamp(cfg.SampleDepthPercent / 100.0, 0.04, 0.35);
        int depthX = Math.Max(8, (int)(activeW * depthFrac));
        int depthY = Math.Max(8, (int)(activeH * depthFrac));

        int ledIdx = 0;
        int maxLeds = rawTargetOut.Length;

        if (cfg.CounterClockwise)
        {
            // installationMethod = 1: Right (bottom->top) -> Top (right->left) -> Left (top->bottom) -> Bottom (left->right)
            SampleEdgeVertical(bgra, rowPitch, activeRight - depthX, activeRight, activeBottom, activeTop, cfg.RightLeds, rawTargetOut, ref ledIdx, maxLeds);
            SampleEdgeHorizontal(bgra, rowPitch, activeRight, activeLeft, activeTop, activeTop + depthY, cfg.TopLeds, rawTargetOut, ref ledIdx, maxLeds);
            SampleEdgeVertical(bgra, rowPitch, activeLeft, activeLeft + depthX, activeTop, activeBottom, cfg.LeftLeds, rawTargetOut, ref ledIdx, maxLeds);
            SampleEdgeHorizontal(bgra, rowPitch, activeLeft, activeRight, activeBottom - depthY, activeBottom, cfg.BottomLeds, rawTargetOut, ref ledIdx, maxLeds);
        }
        else
        {
            // installationMethod = 0: Left (bottom->top) -> Top (left->right) -> Right (top->bottom) -> Bottom (right->left)
            SampleEdgeVertical(bgra, rowPitch, activeLeft, activeLeft + depthX, activeBottom, activeTop, cfg.LeftLeds, rawTargetOut, ref ledIdx, maxLeds);
            SampleEdgeHorizontal(bgra, rowPitch, activeLeft, activeRight, activeTop, activeTop + depthY, cfg.TopLeds, rawTargetOut, ref ledIdx, maxLeds);
            SampleEdgeVertical(bgra, rowPitch, activeRight - depthX, activeRight, activeTop, activeBottom, cfg.RightLeds, rawTargetOut, ref ledIdx, maxLeds);
            SampleEdgeHorizontal(bgra, rowPitch, activeRight, activeLeft, activeBottom - depthY, activeBottom, cfg.BottomLeds, rawTargetOut, ref ledIdx, maxLeds);
        }
    }

    /// <summary>
    /// Applies EMA temporal smoothing, Saturation, Gamma, Brightness, WireMap, and Light Compression.
    /// Returns true if any LED value changed or is still converging.
    /// </summary>
    public bool ApplyColorPipeline(ReadOnlySpan<RgbColor> rawTarget, AppConfig cfg, Span<RgbColor> previewOut, Span<RgbColor> wireOut)
    {
        EnsureGammaLut(Math.Clamp(cfg.Gamma, 0.8, 3.5));

        int count = Math.Min(rawTarget.Length, Math.Min(previewOut.Length, wireOut.Length));
        double alpha = Math.Clamp(cfg.Smoothing, 0.05, 1.0);
        double sat = Math.Clamp(cfg.Saturation, 0.5, 3.0);
        double bright = Math.Clamp(cfg.Brightness / 100.0, 0.0, 1.0);
        int blackCutoff = Math.Clamp(cfg.BlackThreshold, 0, 40);

        bool anyActivity = !_emaInitialized;

        if (!_emaInitialized)
        {
            for (int i = 0; i < count; i++)
            {
                _emaR[i] = rawTarget[i].R;
                _emaG[i] = rawTarget[i].G;
                _emaB[i] = rawTarget[i].B;
            }
            _emaInitialized = true;
        }

        for (int i = 0; i < count; i++)
        {
            _emaR[i] += (rawTarget[i].R - _emaR[i]) * alpha;
            _emaG[i] += (rawTarget[i].G - _emaG[i]) * alpha;
            _emaB[i] += (rawTarget[i].B - _emaB[i]) * alpha;

            if (Math.Abs(rawTarget[i].R - _emaR[i]) > 0.35 ||
                Math.Abs(rawTarget[i].G - _emaG[i]) > 0.35 ||
                Math.Abs(rawTarget[i].B - _emaB[i]) > 0.35)
                anyActivity = true;

            double r = _emaR[i];
            double g = _emaG[i];
            double b = _emaB[i];

            // Black cutoff (prevents muddy gray glow in dark scenes)
            if (r < blackCutoff && g < blackCutoff && b < blackCutoff)
            {
                if (wireOut[i] != RgbColor.Black) anyActivity = true;
                previewOut[i] = RgbColor.Black;
                wireOut[i] = RgbColor.Black;
                continue;
            }

            // Saturation boost around perceptual luma
            if (Math.Abs(sat - 1.0) > 0.01)
            {
                double luma = 0.299 * r + 0.587 * g + 0.114 * b;
                r = Math.Clamp(luma + (r - luma) * sat, 0.0, 255.0);
                g = Math.Clamp(luma + (g - luma) * sat, 0.0, 255.0);
                b = Math.Clamp(luma + (b - luma) * sat, 0.0, 255.0);
            }

            // Gamma correction for realistic LED perceptual brightness
            byte gr = _gammaLut[(int)Math.Round(r)];
            byte gg = _gammaLut[(int)Math.Round(g)];
            byte gb = _gammaLut[(int)Math.Round(b)];

            var scaled = new RgbColor(gr, gg, gb).Scale(bright);
            previewOut[i] = scaled;

            var wire = scaled
                .ApplyLightCompression(cfg.LightCompression)
                .Reorder(cfg.WireMap);
            if (wireOut[i] != wire) anyActivity = true;
            wireOut[i] = wire;
        }

        return anyActivity;
    }

    private static unsafe void SampleEdgeHorizontal(
        byte* bgra, int rowPitch,
        int xStart, int xEnd, int y0, int y1,
        int ledCount, Span<RgbColor> output, ref int ledIdx, int maxLeds)
    {
        if (ledCount <= 0) return;

        int stepY = Math.Max(2, (y1 - y0) / 10);
        double segW = (double)(xEnd - xStart) / ledCount;

        for (int i = 0; i < ledCount && ledIdx < maxLeds; i++)
        {
            int a = (int)Math.Round(xStart + i * segW);
            int b = (int)Math.Round(xStart + (i + 1) * segW);
            int x0 = Math.Min(a, b);
            int x1 = Math.Max(a, b);
            int stepX = Math.Max(2, (x1 - x0) / 10);

            output[ledIdx++] = AverageRegion(bgra, rowPitch, x0, x1, y0, y1, stepX, stepY);
        }
    }

    private static unsafe void SampleEdgeVertical(
        byte* bgra, int rowPitch,
        int x0, int x1, int yStart, int yEnd,
        int ledCount, Span<RgbColor> output, ref int ledIdx, int maxLeds)
    {
        if (ledCount <= 0) return;

        int stepX = Math.Max(2, (x1 - x0) / 10);
        double segH = (double)(yEnd - yStart) / ledCount;

        for (int i = 0; i < ledCount && ledIdx < maxLeds; i++)
        {
            int a = (int)Math.Round(yStart + i * segH);
            int b = (int)Math.Round(yStart + (i + 1) * segH);
            int y0 = Math.Min(a, b);
            int y1 = Math.Max(a, b);
            int stepY = Math.Max(2, (y1 - y0) / 10);

            output[ledIdx++] = AverageRegion(bgra, rowPitch, x0, x1, y0, y1, stepX, stepY);
        }
    }

    private static unsafe RgbColor AverageRegion(
        byte* bgra, int rowPitch,
        int x0, int x1, int y0, int y1, int stepX, int stepY)
    {
        long rSum = 0, gSum = 0, bSum = 0, count = 0;
        for (int y = y0; y < y1; y += stepY)
        {
            byte* row = bgra + y * rowPitch;
            for (int x = x0; x < x1; x += stepX)
            {
                byte* px = row + x * 4;
                bSum += px[0];
                gSum += px[1];
                rSum += px[2];
                count++;
            }
        }

        if (count == 0) return RgbColor.Black;
        return new RgbColor((byte)(rSum / count), (byte)(gSum / count), (byte)(bSum / count));
    }

    private static unsafe void DetectBlackBars(
        byte* bgra, int width, int height, int rowPitch, int threshold,
        out int topBar, out int bottomBar, out int leftBar, out int rightBar)
    {
        int maxV = height / 4; // Up to 25% top & bottom (covers 2.39:1 cinemascope)
        int maxH = width / 4;  // Up to 25% left & right (covers 4:3 pillarbox)
        int scanStep = 4;
        int sampleCols = 16;
        int sampleRows = 12;
        int thresh = Math.Max(10, threshold);

        // Scan top bar downward
        topBar = 0;
        for (int y = 0; y < maxV; y += scanStep)
        {
            if (!IsRowBlack(bgra, rowPitch, y, width, sampleCols, thresh))
                break;
            topBar = y;
        }

        // Scan bottom bar upward
        bottomBar = 0;
        for (int y = 0; y < maxV; y += scanStep)
        {
            if (!IsRowBlack(bgra, rowPitch, height - 1 - y, width, sampleCols, thresh))
                break;
            bottomBar = y;
        }

        // Only apply vertical letterboxing if symmetrical-ish (avoids cropping dark top menu bars in games)
        if (Math.Abs(topBar - bottomBar) > height * 0.08 || (topBar < 16 && bottomBar < 16))
        {
            topBar = 0;
            bottomBar = 0;
        }

        // Scan left bar rightward
        leftBar = 0;
        for (int x = 0; x < maxH; x += scanStep)
        {
            if (!IsColBlack(bgra, rowPitch, x, height, sampleRows, thresh))
                break;
            leftBar = x;
        }

        // Scan right bar leftward
        rightBar = 0;
        for (int x = 0; x < maxH; x += scanStep)
        {
            if (!IsColBlack(bgra, rowPitch, width - 1 - x, height, sampleRows, thresh))
                break;
            rightBar = x;
        }

        if (Math.Abs(leftBar - rightBar) > width * 0.08 || (leftBar < 16 && rightBar < 16))
        {
            leftBar = 0;
            rightBar = 0;
        }
    }

    private static unsafe bool IsRowBlack(byte* bgra, int rowPitch, int y, int width, int samples, int threshold)
    {
        byte* row = bgra + y * rowPitch;
        int step = Math.Max(1, width / samples);
        for (int x = step / 2; x < width; x += step)
        {
            byte* px = row + x * 4;
            if (px[0] > threshold || px[1] > threshold || px[2] > threshold)
                return false;
        }
        return true;
    }

    private static unsafe bool IsColBlack(byte* bgra, int rowPitch, int x, int height, int samples, int threshold)
    {
        int step = Math.Max(1, height / samples);
        for (int y = step / 2; y < height; y += step)
        {
            byte* px = bgra + y * rowPitch + x * 4;
            if (px[0] > threshold || px[1] > threshold || px[2] > threshold)
                return false;
        }
        return true;
    }
}
