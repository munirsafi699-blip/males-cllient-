package club.males.core;

/** Eine Zeile aus shared/catalog.tsv (gleiche Quelle wie der Rust-Launcher). */
public record CatalogEntry(String id, String category, String label, McVersion since, McVersion until,
                           boolean verified, String template) {

    public boolean appliesTo(McVersion v) {
        return v.compareTo(since) >= 0 && (until == null || v.compareTo(until) < 0);
    }

    /** Vollständiger Pfad im Pack. Ab 1.13 heißen die Ordner item/block statt items/blocks. */
    public String pathFor(McVersion v) {
        boolean flat = v.atLeast("1.13");
        return "assets/minecraft/textures/" + template.replace("{item}", flat ? "item" : "items").replace("{block}", flat ? "block" : "blocks");
    }
}
