using SyncRimLite.Capture;
using SyncRimLite.Models;

namespace SyncRimLite.Engine;

public static class CustomEffects
{
    public static void RenderEffect(CustomEffectKind kind, double timeSec, int speed, Span<RgbColor> leds)
    {
        int n = leds.Length;
        double rate = 0.25 + (speed / 100.0) * 2.25;
        double t = timeSec * rate;

        switch (kind)
        {
            case CustomEffectKind.RainbowWave:
                for (int i = 0; i < n; i++)
                {
                    double hue = (i * 360.0 / n + t * 90.0) % 360.0;
                    leds[i] = RgbColor.FromHsv(hue, 1.0, 1.0);
                }
                break;

            case CustomEffectKind.Breathing:
            {
                double wave = 0.5 - 0.5 * Math.Cos(t * 2.2);
                double hue = (timeSec * 14.0) % 360.0;
                double v = 0.08 + 0.92 * Math.Pow(wave, 1.6);
                var c = RgbColor.FromHsv(hue, 0.92, v);
                leds.Fill(c);
                break;
            }

            case CustomEffectKind.SunsetGlow:
                for (int i = 0; i < n; i++)
                {
                    double pos = (double)i / Math.Max(1, n - 1);
                    double shift = 0.5 + 0.5 * Math.Sin(pos * Math.PI * 2.0 + t * 1.1);
                    // Warm amber (18°) -> magenta/coral (335°)
                    double hue = shift < 0.5
                        ? 18.0 + (shift * 2.0) * 25.0
                        : 360.0 - ((shift - 0.5) * 2.0) * 45.0;
                    leds[i] = RgbColor.FromHsv(hue, 0.95, 0.95);
                }
                break;

            case CustomEffectKind.CyberNeon:
                for (int i = 0; i < n; i++)
                {
                    double phase = Math.Sin(i * 0.22 - t * 2.6);
                    // Cyan (185°) <-> Hot Pink (310°)
                    double blend = 0.5 + 0.5 * phase;
                    double hue = 185.0 + blend * 125.0;
                    double val = 0.55 + 0.45 * Math.Abs(phase);
                    leds[i] = RgbColor.FromHsv(hue, 1.0, val);
                }
                break;

            case CustomEffectKind.WarmFire:
                for (int i = 0; i < n; i++)
                {
                    double n1 = Math.Sin(i * 0.7 + t * 4.7);
                    double n2 = Math.Sin(i * 1.3 - t * 6.3);
                    double n3 = Math.Cos(i * 0.35 + t * 2.9);
                    double flicker = Math.Clamp(0.55 + 0.22 * n1 + 0.15 * n2 + 0.12 * n3, 0.15, 1.0);
                    double hue = 8.0 + flicker * 28.0; // deep red-orange to warm gold
                    leds[i] = RgbColor.FromHsv(hue, 0.98, flicker);
                }
                break;

            case CustomEffectKind.OceanPulse:
                for (int i = 0; i < n; i++)
                {
                    double wave = 0.5 + 0.5 * Math.Sin(i * 0.18 + t * 1.7);
                    double wave2 = 0.5 + 0.5 * Math.Cos(i * 0.11 - t * 1.1);
                    double hue = 175.0 + wave * 55.0; // teal -> deep blue
                    double val = 0.30 + 0.70 * (wave * 0.6 + wave2 * 0.4);
                    leds[i] = RgbColor.FromHsv(hue, 0.92, val);
                }
                break;
        }
    }

    public static void RenderAudio(AudioVisualizerKind kind, AudioAnalysisSnapshot audio, double timeSec, Span<RgbColor> leds)
    {
        int n = leds.Length;
        switch (kind)
        {
            case AudioVisualizerKind.SpectrumEdge:
            {
                // Symmetric spectrum mirrored from center outward
                double half = n / 2.0;
                for (int i = 0; i < n; i++)
                {
                    double dist = Math.Abs(i - half) / Math.Max(1.0, half); // 0 center -> 1 ends
                    int band = Math.Clamp((int)(dist * 31.0), 0, 31);
                    double energy = audio.Bands[band];
                    double hue = (210.0 + dist * 165.0 + timeSec * 20.0) % 360.0;
                    double val = energy < 0.04 ? 0.0 : Math.Pow(energy, 1.15);
                    leds[i] = RgbColor.FromHsv(hue, 0.95, val);
                }
                break;
            }

            case AudioVisualizerKind.BassPulse:
            {
                double energy = Math.Clamp(audio.Bass * 0.75 + audio.Level * 0.45, 0.0, 1.0);
                double baseHue = (timeSec * 25.0 + audio.Treble * 120.0) % 360.0;
                for (int i = 0; i < n; i++)
                {
                    double hue = (baseHue + (i * 45.0 / n)) % 360.0;
                    double val = energy < 0.03 ? 0.02 : Math.Pow(energy, 1.1);
                    leds[i] = RgbColor.FromHsv(hue, 0.96, val);
                }
                break;
            }

            case AudioVisualizerKind.SymmetricVu:
            {
                // Rises from both ends (bottom-left & bottom-right) toward top center
                int half = (n + 1) / 2;
                double litCount = Math.Clamp(audio.Level * 1.15, 0.0, 1.0) * half;
                for (int i = 0; i < n; i++)
                {
                    int distFromEnd = Math.Min(i, n - 1 - i);
                    double frac = (double)distFromEnd / Math.Max(1, half - 1);
                    double intensity = Math.Clamp(litCount - distFromEnd, 0.0, 1.0);
                    // Green (130°) -> Yellow (55°) -> Red/Magenta (350°)
                    double hue = frac < 0.65
                        ? 135.0 - (frac / 0.65) * 90.0
                        : 45.0 - ((frac - 0.65) / 0.35) * 55.0;
                    leds[i] = intensity <= 0.01
                        ? RgbColor.Black
                        : RgbColor.FromHsv(hue, 1.0, intensity);
                }
                break;
            }
        }
    }
}
