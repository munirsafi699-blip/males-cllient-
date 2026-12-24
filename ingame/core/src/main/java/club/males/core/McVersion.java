package club.males.core;

import java.util.Arrays;

/** Release-Version wie 1.8.9 oder 1.21.4. Vergleich ergänzt fehlende Stellen mit 0 (1.21 == 1.21.0). */
public final class McVersion implements Comparable<McVersion> {
    private final int[] parts;

    private McVersion(int[] parts) { this.parts = parts; }

    public static McVersion parse(String s) {
        String[] p = s.trim().split("\\.");
        if (p.length == 0 || p.length > 4) throw new IllegalArgumentException("Unbekannte Minecraft-Version: " + s);
        int[] out = new int[p.length];
        for (int i = 0; i < p.length; i++) {
            try { out[i] = Integer.parseInt(p[i]); }
            catch (NumberFormatException e) { throw new IllegalArgumentException("Unbekannte Minecraft-Version: " + s); }
            if (out[i] < 0) throw new IllegalArgumentException("Unbekannte Minecraft-Version: " + s);
        }
        return new McVersion(out);
    }

    @Override public int compareTo(McVersion o) {
        int n = Math.max(parts.length, o.parts.length);
        for (int i = 0; i < n; i++) {
            int a = i < parts.length ? parts[i] : 0, b = i < o.parts.length ? o.parts[i] : 0;
            if (a != b) return Integer.compare(a, b);
        }
        return 0;
    }

    public boolean atLeast(String v) { return compareTo(parse(v)) >= 0; }
    @Override public boolean equals(Object o) { return o instanceof McVersion m && compareTo(m) == 0; }
    @Override public int hashCode() { return Arrays.hashCode(Arrays.copyOf(parts, 4)); }
    @Override public String toString() { return String.join(".", Arrays.stream(parts).mapToObj(Integer::toString).toArray(String[]::new)); }
}
