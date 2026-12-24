package club.males.core;

import java.util.ArrayList;
import java.util.List;

public final class Catalog {
    private Catalog() {}

    public static List<CatalogEntry> parse(String tsv) {
        List<CatalogEntry> out = new ArrayList<>();
        int n = 0;
        for (String line : tsv.split("\\R")) {
            n++;
            if (line.isBlank() || line.startsWith("#")) continue;
            String[] c = line.split("\t", -1);
            if (c.length != 7) throw new IllegalArgumentException("catalog.tsv Zeile " + n + ": 7 Spalten erwartet, gefunden " + c.length);
            out.add(new CatalogEntry(c[0], c[1], c[2], McVersion.parse(c[3]), c[4].isEmpty() ? null : McVersion.parse(c[4]),
                    c[5].equals("ok"), c[6]));
        }
        return out;
    }

    public static List<CatalogEntry> forVersion(List<CatalogEntry> all, McVersion v) {
        return all.stream().filter(e -> e.appliesTo(v)).toList();
    }

    public static List<CatalogEntry> inCategory(List<CatalogEntry> forVersion, String category) {
        return forVersion.stream().filter(e -> e.category().equals(category)).toList();
    }
}
