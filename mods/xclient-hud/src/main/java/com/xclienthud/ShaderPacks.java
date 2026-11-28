package com.xclienthud;

import java.io.IOException;
import java.lang.reflect.Method;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.Optional;
import java.util.stream.Stream;
import net.fabricmc.loader.api.FabricLoader;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.util.Util;

/**
 * Shader packs for the in-game menu. Talks to Iris through reflection (it is an optional
 * mod), so packs switch live; without Iris it writes config/iris.properties the same way the
 * launcher does, and the launcher installs Iris on the next start.
 */
public final class ShaderPacks {
   public record Pack(String name, long size, boolean folder) {
   }

   private static List<Pack> cached = List.of();
   private static long scannedAt;

   private ShaderPacks() {
   }

   public static Path gameDir() {
      return FabricLoader.getInstance().getGameDir();
   }

   public static Path packsDir() {
      return gameDir().resolve("shaderpacks");
   }

   private static Path propsPath() {
      return gameDir().resolve("config").resolve("iris.properties");
   }

   public static boolean irisLoaded() {
      return FabricLoader.getInstance().isModLoaded("iris");
   }

   public static List<Pack> list() {
      long now = System.currentTimeMillis();
      if (now - scannedAt < 2000L) {
         return cached;
      }

      scannedAt = now;
      List<Pack> out = new ArrayList<>();
      Path dir = packsDir();

      try {
         Files.createDirectories(dir);
      } catch (IOException ignored) {
      }

      try (Stream<Path> entries = Files.list(dir)) {
         entries.forEach(p -> {
            String name = p.getFileName().toString();

            try {
               if (Files.isDirectory(p) && Files.isDirectory(p.resolve("shaders"))) {
                  out.add(new Pack(name, 0L, true));
               } else if (Files.isRegularFile(p) && name.toLowerCase(Locale.ROOT).endsWith(".zip")) {
                  out.add(new Pack(name, Files.size(p), false));
               }
            } catch (IOException ignored) {
            }
         });
      } catch (IOException ignored) {
      }

      out.sort((a, b) -> a.name().compareToIgnoreCase(b.name()));
      cached = out;
      return out;
   }

   public static void rescan() {
      scannedAt = 0L;
   }

   /** Active pack name, or null when shaders are off. */
   public static String active() {
      if (irisLoaded()) {
         try {
            Object cfg = irisConfig();
            boolean on = (Boolean)cfg.getClass().getMethod("areShadersEnabled").invoke(cfg);
            Optional<?> name = (Optional<?>)cfg.getClass().getMethod("getShaderPackName").invoke(cfg);
            return on && name.isPresent() ? String.valueOf(name.get()) : null;
         } catch (Throwable ignored) {
         }
      }

      List<String> lines = readProps();
      String pack = null;
      boolean on = false;

      for (String line : lines) {
         int eq = line.indexOf('=');
         if (eq <= 0 || line.startsWith("#")) {
            continue;
         }

         String key = line.substring(0, eq).trim();
         String value = unescape(line.substring(eq + 1).trim());
         if (key.equals("shaderPack")) {
            pack = value;
         } else if (key.equals("enableShaders")) {
            on = value.equals("true");
         }
      }

      return on && pack != null && !pack.isEmpty() ? pack : null;
   }

   /** The pack Iris has selected, even while shaders are switched off. */
   public static String savedPack() {
      if (irisLoaded()) {
         try {
            Object cfg = irisConfig();
            Optional<?> name = (Optional<?>)cfg.getClass().getMethod("getShaderPackName").invoke(cfg);
            return name.map(String::valueOf).orElse(null);
         } catch (Throwable ignored) {
         }
      }

      for (String line : readProps()) {
         int eq = line.indexOf('=');
         if (eq > 0 && !line.startsWith("#") && line.substring(0, eq).trim().equals("shaderPack")) {
            String value = unescape(line.substring(eq + 1).trim());
            return value.isEmpty() ? null : value;
         }
      }

      return null;
   }

   /** Switch to a pack (null turns shaders off). Returns a short status line for the menu. */
   public static String apply(String name) {
      if (irisLoaded()) {
         try {
            Object cfg = irisConfig();
            if (name != null) {
               cfg.getClass().getMethod("setShaderPackName", String.class).invoke(cfg, name);
            }

            cfg.getClass().getMethod("setShadersEnabled", boolean.class).invoke(cfg, name != null);
            cfg.getClass().getMethod("save").invoke(cfg);
            irisClass().getMethod("reload").invoke(null);
            return name == null ? "Shaders off." : "Loaded " + prettyName(name) + ".";
         } catch (Throwable t) {
            // Don't leave a pack that failed to load switched on for every future launch.
            if (name != null) {
               try {
                  Object cfg = irisConfig();
                  cfg.getClass().getMethod("setShadersEnabled", boolean.class).invoke(cfg, false);
                  cfg.getClass().getMethod("save").invoke(cfg);
                  irisClass().getMethod("reload").invoke(null);
               } catch (Throwable ignored) {
               }
            }

            return "Iris couldn't load that pack, so shaders are off.";
         }
      }

      try {
         if (name == null) {
            writeProps("enableShaders", "false", null, null);
            return "Shaders off.";
         }

         writeProps("shaderPack", name, "enableShaders", "true");
         return "Saved. Restart Minecraft and X Client adds Iris for you.";
      } catch (IOException e) {
         return "Couldn't save shader settings.";
      }
   }

   /** Iris's own per-pack options screen (quality, shadows, …). */
   public static boolean openIrisScreen(Minecraft mc, Screen parent) {
      if (!irisLoaded() || mc == null) {
         return false;
      }

      try {
         Class<?> cls = Class.forName("net.irisshaders.iris.gui.screen.ShaderPackScreen");
         Screen screen = (Screen)cls.getConstructor(Screen.class).newInstance(parent);
         mc.gui.setScreen(screen);
         return true;
      } catch (Throwable t) {
         return false;
      }
   }

   public static void openFolder() {
      try {
         Files.createDirectories(packsDir());
      } catch (IOException ignored) {
      }

      Compat.open(packsDir());
   }

   public static String prettyName(String name) {
      String n = name;
      if (n.toLowerCase(Locale.ROOT).endsWith(".zip")) {
         n = n.substring(0, n.length() - 4);
      }

      return n.replace('_', ' ');
   }

   private static Class<?> irisClass() throws ClassNotFoundException {
      return Class.forName("net.irisshaders.iris.Iris");
   }

   private static Object irisConfig() throws Exception {
      Method m = irisClass().getMethod("getIrisConfig");
      return m.invoke(null);
   }

   private static List<String> readProps() {
      try {
         return Files.readAllLines(propsPath(), StandardCharsets.UTF_8);
      } catch (IOException e) {
         return new ArrayList<>();
      }
   }

   /** Rewrites only the keys we own; everything else Iris wrote stays as it was. */
   private static void writeProps(String k1, String v1, String k2, String v2) throws IOException {
      List<String> lines = new ArrayList<>(readProps());
      boolean seen1 = false;
      boolean seen2 = k2 == null;

      for (int i = 0; i < lines.size(); i++) {
         String line = lines.get(i);
         int eq = line.indexOf('=');
         if (eq <= 0 || line.startsWith("#")) {
            continue;
         }

         String key = line.substring(0, eq).trim();
         if (key.equals(k1)) {
            lines.set(i, k1 + "=" + escape(v1));
            seen1 = true;
         } else if (k2 != null && key.equals(k2)) {
            lines.set(i, k2 + "=" + escape(v2));
            seen2 = true;
         }
      }

      if (!seen1) {
         lines.add(k1 + "=" + escape(v1));
      }

      if (!seen2) {
         lines.add(k2 + "=" + escape(v2));
      }

      Files.createDirectories(propsPath().getParent());
      Files.write(propsPath(), lines, StandardCharsets.UTF_8);
   }

   private static String escape(String v) {
      return v.replaceAll("([\\\\:=#! ])", "\\\\$1");
   }

   private static String unescape(String v) {
      return v.replaceAll("\\\\(.)", "$1");
   }
}
