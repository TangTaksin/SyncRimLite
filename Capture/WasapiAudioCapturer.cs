using NAudio.Wave;

namespace SyncRimLite.Capture;

public sealed class AudioAnalysisSnapshot
{
    public double Level { get; set; }
    public double Bass { get; set; }
    public double Mid { get; set; }
    public double Treble { get; set; }
    public double[] Bands { get; } = new double[32];
}

public sealed class WasapiAudioCapturer : IDisposable
{
    private const int FftSize = 512;
    private readonly double[] _ring = new double[FftSize];
    private readonly double[] _fftReal = new double[FftSize];
    private readonly double[] _fftImag = new double[FftSize];
    private readonly double[] _hann = new double[FftSize];
    private readonly object _lock = new();

    private WasapiLoopbackCapture? _capture;
    private int _ringPos;
    private bool _running;

    private double _smoothBass;
    private double _smoothMid;
    private double _smoothTreble;
    private double _smoothLevel;
    private readonly double[] _smoothBands = new double[32];
    private double _agcPeak = 0.15;

    public bool IsRunning => _running;

    public WasapiAudioCapturer()
    {
        for (int i = 0; i < FftSize; i++)
            _hann[i] = 0.5 * (1.0 - Math.Cos(2.0 * Math.PI * i / (FftSize - 1)));
    }

    public void Start()
    {
        if (_running) return;
        try
        {
            _capture = new WasapiLoopbackCapture();
            _capture.DataAvailable += OnDataAvailable;
            _capture.RecordingStopped += (_, _) => _running = false;
            _capture.StartRecording();
            _running = true;
        }
        catch
        {
            Stop();
        }
    }

    public void Stop()
    {
        _running = false;
        if (_capture != null)
        {
            try { _capture.StopRecording(); } catch { }
            try { _capture.Dispose(); } catch { }
            _capture = null;
        }
    }

    private void OnDataAvailable(object? sender, WaveInEventArgs e)
    {
        if (e.BytesRecorded == 0 || _capture == null) return;
        var fmt = _capture.WaveFormat;
        int channels = Math.Max(1, fmt.Channels);
        int bytesPerSample = fmt.BitsPerSample / 8;
        if (bytesPerSample != 4) return; // WASAPI loopback uses 32-bit IEEE float

        int frameSize = channels * 4;
        int frames = e.BytesRecorded / frameSize;

        lock (_lock)
        {
            for (int i = 0; i < frames; i++)
            {
                float mono = 0;
                int baseOffset = i * frameSize;
                for (int ch = 0; ch < channels; ch++)
                {
                    mono += BitConverter.ToSingle(e.Buffer, baseOffset + ch * 4);
                }
                mono /= channels;
                _ring[_ringPos] = mono;
                _ringPos = (_ringPos + 1) % FftSize;
            }
        }
    }

    public void ReadSnapshot(double sensitivity, AudioAnalysisSnapshot dest)
    {
        double rms = 0;
        lock (_lock)
        {
            for (int i = 0; i < FftSize; i++)
            {
                double s = _ring[(_ringPos + i) % FftSize];
                rms += s * s;
                _fftReal[i] = s * _hann[i];
                _fftImag[i] = 0;
            }
        }
        rms = Math.Sqrt(rms / FftSize);

        // Simple Automatic Gain Control
        _agcPeak = Math.Max(0.05, _agcPeak * 0.992);
        if (rms > _agcPeak) _agcPeak = rms;

        FftInPlace(_fftReal, _fftImag);

        // Compute 32 logarithmic-ish frequency bands from bins 1..255
        double bass = 0, mid = 0, treble = 0;
        int half = FftSize / 2;
        double gain = sensitivity / Math.Max(0.08, _agcPeak * 18.0);

        for (int b = 0; b < 32; b++)
        {
            int startBin = Math.Max(1, (int)Math.Pow(half, b / 32.0));
            int endBin = Math.Max(startBin + 1, (int)Math.Pow(half, (b + 1) / 32.0));
            endBin = Math.Min(endBin, half);

            double sum = 0;
            for (int k = startBin; k < endBin; k++)
            {
                double mag = Math.Sqrt(_fftReal[k] * _fftReal[k] + _fftImag[k] * _fftImag[k]);
                sum += mag;
            }

            double val = Math.Clamp((sum / (endBin - startBin)) * gain, 0.0, 1.0);
            _smoothBands[b] = val > _smoothBands[b]
                ? _smoothBands[b] * 0.35 + val * 0.65
                : _smoothBands[b] * 0.80 + val * 0.20;
            dest.Bands[b] = _smoothBands[b];

            if (b < 8) bass += _smoothBands[b];
            else if (b < 20) mid += _smoothBands[b];
            else treble += _smoothBands[b];
        }

        bass /= 8.0;
        mid /= 12.0;
        treble /= 12.0;
        double level = Math.Clamp((rms / _agcPeak) * (sensitivity * 0.65), 0.0, 1.0);

        _smoothBass = bass > _smoothBass ? bass : _smoothBass * 0.82 + bass * 0.18;
        _smoothMid = mid > _smoothMid ? mid : _smoothMid * 0.82 + mid * 0.18;
        _smoothTreble = treble > _smoothTreble ? treble : _smoothTreble * 0.82 + treble * 0.18;
        _smoothLevel = level > _smoothLevel ? level : _smoothLevel * 0.82 + level * 0.18;

        dest.Bass = _smoothBass;
        dest.Mid = _smoothMid;
        dest.Treble = _smoothTreble;
        dest.Level = _smoothLevel;
    }

    private static void FftInPlace(double[] real, double[] imag)
    {
        int n = real.Length;
        int j = 0;
        for (int i = 0; i < n; i++)
        {
            if (i < j)
            {
                (real[i], real[j]) = (real[j], real[i]);
                (imag[i], imag[j]) = (imag[j], imag[i]);
            }
            int m = n >> 1;
            while (m >= 1 && j >= m)
            {
                j -= m;
                m >>= 1;
            }
            j += m;
        }

        for (int len = 2; len <= n; len <<= 1)
        {
            double ang = -2.0 * Math.PI / len;
            double wlenRe = Math.Cos(ang);
            double wlenIm = Math.Sin(ang);
            for (int i = 0; i < n; i += len)
            {
                double wRe = 1.0, wIm = 0.0;
                int half = len >> 1;
                for (int k = 0; k < half; k++)
                {
                    int u = i + k;
                    int v = u + half;
                    double tRe = real[v] * wRe - imag[v] * wIm;
                    double tIm = real[v] * wIm + imag[v] * wRe;
                    real[v] = real[u] - tRe;
                    imag[v] = imag[u] - tIm;
                    real[u] += tRe;
                    imag[u] += tIm;

                    double nextRe = wRe * wlenRe - wIm * wlenIm;
                    wIm = wRe * wlenIm + wIm * wlenRe;
                    wRe = nextRe;
                }
            }
        }
    }

    public void Dispose() => Stop();
}
