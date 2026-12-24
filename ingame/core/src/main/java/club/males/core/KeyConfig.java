package club.males.core;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;

/**
 * Konfigurierbare Tasten (Studio = K, Mod-Menü, HUD-Editor). Gespeichert als einfache key=value-Datei.
 * Werte sind GLFW-Tastencodes (ab 1.13) bzw. LWJGL2-Codes (1.8.9); die Zuordnung übernimmt der Adapter.
 * Die Konfliktprüfung ist versionsunabhängig.
 */
public final class KeyConfig {
    public static final String STUDIO = "studio";
    public static final String MOD_MENU = "modmenu";
    public static final String HUD_EDITOR = "hudeditor";

    private final Map<String, String> keys = new LinkedHashMap<>();

    public KeyConfig() {
        keys.put(STUDIO, "K");
        keys.put(MOD_MENU, "RIGHT_SHIFT");
        keys.put(HUD_EDITOR, "H");
    }

    public String get(String action) {
        String k = keys.get(action);
        if (k == null) throw new IllegalArgumentException("Unbekannte Aktion: " + action);
        return k;
    }

    /** Setzt eine Taste. Gibt die Aktion zurück, mit der sie kollidiert (oder null) und setzt in dem Fall NICHT. */
    public String trySet(String action, String key) {
        if (!keys.containsKey(action)) throw new IllegalArgumentException("Unbekannte Aktion: " + action);
        String norm = key.trim().toUpperCase(Locale.ROOT);
        if (norm.isEmpty() || !norm.matches("[A-Z0-9_]{1,24}")) throw new IllegalArgumentException("Ungültige Taste: " + key);
        for (Map.Entry<String, String> e : keys.entrySet())
            if (!e.getKey().equals(action) && e.getValue().equals(norm)) return e.getKey();
        keys.put(action, norm);
        return null;
    }

    public void save(Path file) throws IOException {
        StringBuilder sb = new StringBuilder();
        keys.forEach((k, v) -> sb.append(k).append('=').append(v).append('\n'));
        Files.createDirectories(file.toAbsolutePath().getParent());
        Path tmp = file.resolveSibling(file.getFileName() + ".tmp");
        Files.writeString(tmp, sb.toString(), StandardCharsets.UTF_8);
        Files.move(tmp, file, StandardCopyOption.REPLACE_EXISTING, StandardCopyOption.ATOMIC_MOVE);
    }

    public static KeyConfig load(Path file) throws IOException {
        KeyConfig c = new KeyConfig();
        if (!Files.exists(file)) return c;
        for (String line : Files.readAllLines(file, StandardCharsets.UTF_8)) {
            int i = line.indexOf('=');
            if (i > 0) {
                try { c.trySet(line.substring(0, i).trim(), line.substring(i + 1)); }
                catch (IllegalArgumentException ignored) { /* kaputte Zeile: Standard behalten */ }
            }
        }
        return c;
    }
}
