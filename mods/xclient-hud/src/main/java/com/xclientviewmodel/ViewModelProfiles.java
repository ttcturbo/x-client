package com.xclientviewmodel;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Base64;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import net.fabricmc.loader.api.FabricLoader;

/**
 * Saved View Model setups (Right Shift menu → View Model → Misc → Profiles).
 * Stored in config/xclient-viewmodel-profiles.json; the live settings stay in xclient-viewmodel.json.
 */
public final class ViewModelProfiles {
    public static final int MAX_NAME = 24;
    private static final String CODE_PREFIX = "XVM1:";
    private static final Gson GSON = new GsonBuilder().setPrettyPrinting().create();

    private static final class Store {
        String active = "";
        LinkedHashMap<String, ViewModelConfig> profiles = new LinkedHashMap<>();
    }

    private static Store store;

    private ViewModelProfiles() {}

    private static Path file() {
        return FabricLoader.getInstance().getConfigDir().resolve("xclient-viewmodel-profiles.json");
    }

    private static Store store() {
        if (store != null) return store;
        store = new Store();
        try {
            Path f = file();
            if (Files.exists(f)) {
                Store s = GSON.fromJson(Files.readString(f), Store.class);
                if (s != null) {
                    if (s.profiles == null) s.profiles = new LinkedHashMap<>();
                    if (s.active == null) s.active = "";
                    s.profiles.values().forEach(ViewModelProfiles::fix);
                    s.profiles.values().removeIf(c -> c == null);
                    store = s;
                }
            }
        } catch (Exception e) {
            XClientViewModel.LOG.warn("Could not read View Model profiles", e);
        }
        return store;
    }

    private static void write() {
        try {
            Path f = file();
            Files.createDirectories(f.getParent());
            Files.writeString(f, GSON.toJson(store()));
        } catch (Exception e) {
            XClientViewModel.LOG.warn("Could not save View Model profiles", e);
        }
    }

    private static ViewModelConfig fix(ViewModelConfig c) {
        if (c == null) return null;
        if (c.mainHand == null) c.mainHand = new ViewModelConfig.Hand();
        if (c.offHand == null) c.offHand = new ViewModelConfig.Hand();
        if (c.swingMode == null) c.swingMode = ViewModelConfig.SwingMode.DEFAULT;
        c.mainHand.prune();
        c.offHand.prune();
        return c;
    }

    public static String clean(String name) {
        String n = name == null ? "" : name.replaceAll("[\\p{Cntrl}]", "").trim();
        return n.length() > MAX_NAME ? n.substring(0, MAX_NAME).trim() : n;
    }

    public static List<String> names() {
        return new ArrayList<>(store().profiles.keySet());
    }

    public static boolean exists(String name) {
        return store().profiles.containsKey(name);
    }

    /** The profile last loaded or saved, as long as the settings haven't been changed since. */
    public static String active() {
        Store s = store();
        ViewModelConfig saved = s.profiles.get(s.active);
        if (saved == null) return "";
        return GSON.toJson(saved).equals(GSON.toJson(ViewModelConfig.settings())) ? s.active : "";
    }

    /** Saves the current settings under this name (overwrites a profile with the same name). */
    public static boolean saveCurrent(String name) {
        String n = clean(name);
        if (n.isEmpty()) return false;
        Store s = store();
        s.profiles.put(n, ViewModelConfig.settings().copy());
        s.active = n;
        write();
        return true;
    }

    /** Makes this profile the live settings. */
    public static boolean load(String name) {
        Store s = store();
        ViewModelConfig cfg = s.profiles.get(name);
        if (cfg == null) return false;
        ViewModelConfig.set(fix(cfg.copy()));
        ViewModelConfig.save();
        s.active = name;
        write();
        return true;
    }

    public static void delete(String name) {
        Store s = store();
        if (s.profiles.remove(name) != null) {
            if (name.equals(s.active)) s.active = "";
            write();
        }
    }

    /** Renames a profile and keeps its spot in the list. False if the new name is empty or taken. */
    public static boolean rename(String from, String to) {
        String n = clean(to);
        Store s = store();
        if (n.isEmpty() || !s.profiles.containsKey(from)) return false;
        if (n.equals(from)) return true;
        if (s.profiles.containsKey(n)) return false;
        LinkedHashMap<String, ViewModelConfig> next = new LinkedHashMap<>();
        for (Map.Entry<String, ViewModelConfig> e : s.profiles.entrySet()) {
            next.put(e.getKey().equals(from) ? n : e.getKey(), e.getValue());
        }
        s.profiles = next;
        if (from.equals(s.active)) s.active = n;
        write();
        return true;
    }

    /** Moves a profile one spot up (-1) or down (+1). */
    public static void move(String name, int dir) {
        Store s = store();
        List<String> keys = new ArrayList<>(s.profiles.keySet());
        int i = keys.indexOf(name);
        int j = i + dir;
        if (i < 0 || j < 0 || j >= keys.size()) return;
        keys.set(i, keys.get(j));
        keys.set(j, name);
        LinkedHashMap<String, ViewModelConfig> next = new LinkedHashMap<>();
        for (String k : keys) next.put(k, s.profiles.get(k));
        s.profiles = next;
        write();
    }

    /** A short text code friends can paste in to get the same profile. */
    public static String shareCode(String name) {
        ViewModelConfig cfg = store().profiles.get(name);
        if (cfg == null) return "";
        JsonObject o = new JsonObject();
        o.addProperty("name", name);
        o.add("settings", GSON.toJsonTree(cfg));
        return CODE_PREFIX + Base64.getUrlEncoder().withoutPadding()
                .encodeToString(o.toString().getBytes(StandardCharsets.UTF_8));
    }

    /**
     * Adds a profile from a share code. Returns its name, or null if the code is bad.
     * A name that's already taken gets " (2)", " (3)"… added.
     */
    public static String importCode(String code) {
        try {
            String c = code == null ? "" : code.trim();
            if (!c.startsWith(CODE_PREFIX)) return null;
            String json = new String(Base64.getUrlDecoder().decode(c.substring(CODE_PREFIX.length())), StandardCharsets.UTF_8);
            JsonObject o = JsonParser.parseString(json).getAsJsonObject();
            ViewModelConfig cfg = fix(GSON.fromJson(o.get("settings"), ViewModelConfig.class));
            if (cfg == null) return null;
            String base = clean(o.has("name") ? o.get("name").getAsString() : "");
            if (base.isEmpty()) base = "Imported";
            String name = base;
            for (int i = 2; exists(name); i++) {
                String suffix = " (" + i + ")";
                name = (base.length() + suffix.length() > MAX_NAME ? base.substring(0, MAX_NAME - suffix.length()) : base) + suffix;
            }
            store().profiles.put(name, cfg);
            write();
            return name;
        } catch (Exception e) {
            return null;
        }
    }
}
