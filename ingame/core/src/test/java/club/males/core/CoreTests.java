package club.males.core;

import java.nio.file.*;
import java.util.*;
import java.util.zip.CRC32;

/** Minimaler Testläufer ohne externe Bibliotheken (kein Netzwerk nötig). Exit-Code 1 bei Fehlern. */
public final class CoreTests {
    static int failed = 0, passed = 0;

    static void check(String name, boolean ok) {
        if (ok) passed++; else { failed++; System.out.println("FEHLER: " + name); }
    }

    static void throwsIae(String name, Runnable r) {
        try { r.run(); check(name, false); } catch (IllegalArgumentException e) { check(name, true); }
    }

    static byte[] png(int w, int h) throws Exception {
        // minimal gültiges PNG (RGBA, ein IDAT mit gespeichertem Deflate-Block)
        java.io.ByteArrayOutputStream raw = new java.io.ByteArrayOutputStream();
        for (int y = 0; y < h; y++) { raw.write(0); for (int x = 0; x < w * 4; x++) raw.write(200); }
        java.util.zip.Deflater d = new java.util.zip.Deflater();
        d.setInput(raw.toByteArray()); d.finish();
        byte[] buf = new byte[raw.size() + 100]; int n = d.deflate(buf);
        java.io.ByteArrayOutputStream o = new java.io.ByteArrayOutputStream();
        o.write(new byte[]{(byte) 0x89, 'P', 'N', 'G', 0x0D, 0x0A, 0x1A, 0x0A});
        byte[] ihdr = new byte[13];
        put(ihdr, 0, w); put(ihdr, 4, h); ihdr[8] = 8; ihdr[9] = 6;
        chunk(o, "IHDR", ihdr); chunk(o, "IDAT", Arrays.copyOf(buf, n)); chunk(o, "IEND", new byte[0]);
        return o.toByteArray();
    }
    static void put(byte[] b, int i, int v) { b[i] = (byte) (v >>> 24); b[i + 1] = (byte) (v >>> 16); b[i + 2] = (byte) (v >>> 8); b[i + 3] = (byte) v; }
    static void chunk(java.io.ByteArrayOutputStream o, String t, byte[] data) throws Exception {
        byte[] len = new byte[4]; put(len, 0, data.length); o.write(len);
        byte[] td = new byte[4 + data.length];
        System.arraycopy(t.getBytes("US-ASCII"), 0, td, 0, 4); System.arraycopy(data, 0, td, 4, data.length);
        o.write(td); CRC32 c = new CRC32(); c.update(td); byte[] cb = new byte[4]; put(cb, 0, (int) c.getValue()); o.write(cb);
    }

    public static void main(String[] args) throws Exception {
        String tsv = Files.readString(Path.of(args[0]));
        List<CatalogEntry> all = Catalog.parse(tsv);
        check("Katalog nicht leer", all.size() > 100);

        // Versionen
        check("1.21 == 1.21.0", McVersion.parse("1.21").equals(McVersion.parse("1.21.0")));
        check("1.8.9 < 1.13", McVersion.parse("1.8.9").compareTo(McVersion.parse("1.13")) < 0);
        throwsIae("Snapshot abgelehnt", () -> McVersion.parse("24w14a"));

        // Pfade je Version (müssen mit den Rust-Tests übereinstimmen)
        PackWorkspace w189 = new PackWorkspace(Path.of("/x"), McVersion.parse("1.8.9"), all);
        PackWorkspace w1214 = new PackWorkspace(Path.of("/x"), McVersion.parse("1.21.4"), all);
        check("1.8.9 diamond_sword", w189.entry("diamond_sword").pathFor(McVersion.parse("1.8.9")).equals("assets/minecraft/textures/items/diamond_sword.png"));
        check("1.21.4 diamond_sword", w1214.entry("diamond_sword").pathFor(McVersion.parse("1.21.4")).equals("assets/minecraft/textures/item/diamond_sword.png"));
        check("1.21.4 gold_sword", w1214.entry("gold_sword").pathFor(McVersion.parse("1.21.4")).endsWith("item/golden_sword.png"));
        check("1.21.4 worn armor neu", w1214.entry("diamond_worn_1").pathFor(McVersion.parse("1.21.4")).endsWith("entity/equipment/humanoid/diamond.png"));
        throwsIae("mace in 1.8.9 nicht vorhanden", () -> w189.entry("mace"));
        check("mace in 1.21.4", w1214.entry("mace") != null);
        for (String cat : List.of("swords", "weapons", "shields", "armor", "pvp_items", "effects", "gui"))
            check("Kategorie " + cat + " in 1.21.4 befüllt", !w1214.entries(cat).isEmpty());

        // Import
        Path dir = Files.createTempDirectory("males-java-test");
        PackWorkspace ws = new PackWorkspace(dir, McVersion.parse("1.8.9"), all);
        List<String> warn = ws.importTexture("diamond_sword", png(16, 16));
        check("keine Warnung bei 16x16", warn.isEmpty());
        check("Datei existiert", ws.has("diamond_sword") && Files.exists(dir.resolve("assets/minecraft/textures/items/diamond_sword.png")));
        check("Warnung nicht quadratisch", ws.importTexture("iron_sword", png(16, 12)).stream().anyMatch(s -> s.contains("nicht quadratisch")));
        check("Warnung Zweierpotenz", ws.importTexture("stone_sword", png(24, 24)).stream().anyMatch(s -> s.contains("Zweierpotenz")));
        try { ws.importTexture("gold_sword", "kein png".getBytes()); check("kaputtes PNG", false); } catch (IllegalArgumentException e) { check("kaputtes PNG abgelehnt", !ws.has("gold_sword")); }
        byte[] broken = png(16, 16); broken[40] ^= 0x55;
        throwsIae("PNG mit CRC-Fehler", () -> Png.check(broken));
        check("entfernen", ws.remove("diamond_sword") && !ws.has("diamond_sword"));
        check("kein temp-Rest", Files.list(dir.resolve("assets/minecraft/textures/items")).noneMatch(p -> p.getFileName().toString().endsWith(".tmp")));

        // Tasten
        KeyConfig k = new KeyConfig();
        check("Standard K", k.get(KeyConfig.STUDIO).equals("K"));
        check("Konflikt erkannt", KeyConfig.STUDIO.equals(k.trySet(KeyConfig.HUD_EDITOR, "k")) && k.get(KeyConfig.HUD_EDITOR).equals("H"));
        check("Umbelegen ok", k.trySet(KeyConfig.STUDIO, "j") == null && k.get(KeyConfig.STUDIO).equals("J"));
        throwsIae("ungültige Taste", () -> k.trySet(KeyConfig.STUDIO, "../x"));
        Path cfg = dir.resolve("cfg/keys.properties");
        k.save(cfg);
        check("Tasten überleben Neustart", KeyConfig.load(cfg).get(KeyConfig.STUDIO).equals("J"));
        Files.writeString(cfg, "studio=\nquatsch\nmodmenu=O\n");
        KeyConfig bad = KeyConfig.load(cfg);
        check("kaputte Zeilen ignoriert", bad.get(KeyConfig.STUDIO).equals("K") && bad.get(KeyConfig.MOD_MENU).equals("O"));

        System.out.println(passed + " bestanden, " + failed + " fehlgeschlagen");
        System.exit(failed == 0 ? 0 : 1);
    }
}
