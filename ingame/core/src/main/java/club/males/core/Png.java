package club.males.core;

import java.util.zip.CRC32;

/** Prüft PNG-Struktur (Signatur, Blöcke, CRC). Dekodiert nichts. */
public final class Png {
    private Png() {}

    public record Info(int width, int height) {}

    public static Info check(byte[] b) {
        byte[] sig = {(byte) 0x89, 'P', 'N', 'G', 0x0D, 0x0A, 0x1A, 0x0A};
        if (b == null || b.length < 45) throw new IllegalArgumentException("Keine gültige PNG-Datei: zu kurz");
        for (int i = 0; i < 8; i++) if (b[i] != sig[i]) throw new IllegalArgumentException("Keine gültige PNG-Datei: Signatur fehlt");
        int p = 8, w = 0, h = 0;
        boolean first = true;
        while (true) {
            if (p + 12 > b.length) throw new IllegalArgumentException("Keine gültige PNG-Datei: abgeschnitten");
            long len = u32(b, p);
            if (len > b.length - p - 12L) throw new IllegalArgumentException("Keine gültige PNG-Datei: abgeschnitten");
            int l = (int) len;
            CRC32 crc = new CRC32();
            crc.update(b, p + 4, 4 + l);
            if (crc.getValue() != u32(b, p + 8 + l)) throw new IllegalArgumentException("Keine gültige PNG-Datei: Prüfsumme eines Blocks stimmt nicht");
            boolean ihdr = b[p + 4] == 'I' && b[p + 5] == 'H' && b[p + 6] == 'D' && b[p + 7] == 'R';
            if (first) {
                if (!ihdr || l != 13) throw new IllegalArgumentException("Keine gültige PNG-Datei: IHDR fehlt");
                w = (int) u32(b, p + 8);
                h = (int) u32(b, p + 12);
                first = false;
            }
            boolean iend = b[p + 4] == 'I' && b[p + 5] == 'E' && b[p + 6] == 'N' && b[p + 7] == 'D';
            p += 12 + l;
            if (iend) break;
        }
        if (w <= 0 || h <= 0 || w > 8192 || h > 8192) throw new IllegalArgumentException("Keine gültige PNG-Datei: unzulässige Größe " + w + "×" + h);
        return new Info(w, h);
    }

    private static long u32(byte[] b, int i) {
        return ((b[i] & 0xFFL) << 24) | ((b[i + 1] & 0xFFL) << 16) | ((b[i + 2] & 0xFFL) << 8) | (b[i + 3] & 0xFFL);
    }
}
