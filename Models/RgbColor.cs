namespace SyncRimLite.Models;

public readonly record struct RgbColor(byte R, byte G, byte B)
{
    public static readonly RgbColor Black = new(0, 0, 0);
    public static readonly RgbColor White = new(255, 255, 255);

    public Color ToDrawingColor() => Color.FromArgb(R, G, B);

    public static RgbColor FromDrawingColor(Color c) => new(c.R, c.G, c.B);

    public static RgbColor FromHsv(double h, double s, double v)
    {
        h = ((h % 360.0) + 360.0) % 360.0;
        s = Math.Clamp(s, 0.0, 1.0);
        v = Math.Clamp(v, 0.0, 1.0);

        double c = v * s;
        double x = c * (1.0 - Math.Abs((h / 60.0) % 2.0 - 1.0));
        double m = v - c;

        double r1, g1, b1;
        if (h < 60) { r1 = c; g1 = x; b1 = 0; }
        else if (h < 120) { r1 = x; g1 = c; b1 = 0; }
        else if (h < 180) { r1 = 0; g1 = c; b1 = x; }
        else if (h < 240) { r1 = 0; g1 = x; b1 = c; }
        else if (h < 300) { r1 = x; g1 = 0; b1 = c; }
        else { r1 = c; g1 = 0; b1 = x; }

        return new RgbColor(
            (byte)Math.Clamp(Math.Round((r1 + m) * 255.0), 0, 255),
            (byte)Math.Clamp(Math.Round((g1 + m) * 255.0), 0, 255),
            (byte)Math.Clamp(Math.Round((b1 + m) * 255.0), 0, 255)
        );
    }

    public RgbColor Reorder(string wireMap) => wireMap switch
    {
        "RBG" => new RgbColor(R, B, G),
        "GRB" => new RgbColor(G, R, B),
        "GBR" => new RgbColor(G, B, R),
        "BRG" => new RgbColor(B, R, G),
        "BGR" => new RgbColor(B, G, R),
        _ => this
    };

    public RgbColor ApplyLightCompression(bool enabled)
    {
        if (!enabled) return this;
        int sum = R + G + B;
        if (sum <= 255) return this;
        double scale = 255.0 / sum;
        return new RgbColor(
            (byte)(R * scale),
            (byte)(G * scale),
            (byte)(B * scale)
        );
    }

    public RgbColor Scale(double factor)
    {
        factor = Math.Clamp(factor, 0.0, 1.0);
        return new RgbColor(
            (byte)Math.Clamp(Math.Round(R * factor), 0, 255),
            (byte)Math.Clamp(Math.Round(G * factor), 0, 255),
            (byte)Math.Clamp(Math.Round(B * factor), 0, 255)
        );
    }
}
