package club.males.core;

import java.io.IOException;
import java.nio.file.*;
import java.util.ArrayList;
import java.util.List;

/**
 * Arbeitet auf einem entpackten Pack-Ordner (derselbe, den der Launcher unter resourcepacks/<slug> anlegt).
 * Schreibt atomar (temp + move), damit ein Absturz nie eine halbe PNG hinterlässt.
 */
public final class PackWorkspace {
    private final Path root;
    private final McVersion version;
    private final List<CatalogEntry> catalog;

    public PackWorkspace(Path root, McVersion version, List<CatalogEntry> allEntries) {
        this.root = root;
        this.version = version;
        this.catalog = Catalog.forVersion(allEntries, version);
    }

    public List<CatalogEntry> entries(String category) { return Catalog.inCategory(catalog, category); }

    public CatalogEntry entry(String id) {
        return catalog.stream().filter(e -> e.id().equals(id)).findFirst()
                .orElseThrow(() -> new IllegalArgumentException("'" + id + "' gibt es in Minecraft " + version + " nicht."));
    }

    public Path fileFor(String id) { return root.resolve(entry(id).pathFor(version)).normalize(); }

    public boolean has(String id) { return Files.isRegularFile(fileFor(id)); }

    /** Gibt Warnungen zurück (leer = alles in Ordnung). Wirft bei ungültigen PNGs, ohne etwas zu schreiben. */
    public List<String> importTexture(String id, byte[] png) throws IOException {
        CatalogEntry e = entry(id);
        Png.Info info = Png.check(png);
        List<String> warn = new ArrayList<>();
        boolean icon = e.template().startsWith("{item}");
        if (icon && info.width() != info.height())
            warn.add("Die Textur ist nicht quadratisch (" + info.width() + "×" + info.height() + ").");
        else if (icon && Integer.bitCount(info.width()) != 1)
            warn.add(info.width() + "×" + info.width() + " ist keine Zweierpotenz (16, 32, 64 …).");
        if (!e.verified()) warn.add("Dieser Pfad ist noch nicht gegen das Spiel geprüft.");
        Path target = fileFor(id);
        if (!target.startsWith(root.normalize())) throw new IOException("Unsicherer Pfad: " + target);
        Files.createDirectories(target.getParent());
        Path tmp = target.resolveSibling("." + target.getFileName() + ".tmp");
        Files.write(tmp, png);
        Files.move(tmp, target, StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.ATOMIC_MOVE);
        return warn;
    }

    public boolean remove(String id) throws IOException { return Files.deleteIfExists(fileFor(id)); }
}
