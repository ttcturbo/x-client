package com.xclienthud;

import com.mojang.blaze3d.platform.InputConstants;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.CopyOnWriteArrayList;
import java.util.regex.Matcher;
import java.util.regex.Pattern;
import net.minecraft.client.Minecraft;
import net.minecraft.resources.ResourceKey;
import net.minecraft.world.level.Level;

/**
 * Waypoints plus their display options, kept in %APPDATA%\.xclient\waypoints.json.
 * The file is re-read when it changes on disk so the launcher can edit it too.
 */
public final class WaypointStore {
   public static final int DEFAULT_ADD_UIO = 48;
   public static final int DEFAULT_DEATH_KEEP = 3;
   public static final String[] COLOR_PRESETS = new String[]{
      "#a855f7", "#22d3ee", "#f43f5e", "#22c55e", "#f59e0b", "#ffffff", "#3b82f6", "#eab308", "#ec4899", "#14b8a6", "#f97316", "#94a3b8"
   };
   /** Max distance steps; 0 means no limit. */
   public static final int[] RANGE_STEPS = new int[]{0, 64, 128, 256, 512, 1000, 2500, 5000, 10000};
   private static final List<Waypoint> WAYPOINTS = new CopyOnWriteArrayList<>();
   private static int addKeycode = 48;
   private static int deathKeep = 3;
   private static long lastReloadAt;
   private static long lastMtime = Long.MIN_VALUE;

   // ------------------------------------------------------------- display options
   public static boolean beam = true;
   public static boolean showName = true;
   public static boolean showDistance = true;
   public static boolean showCoords = false;
   public static boolean showIcon = true;
   public static boolean arrows = true;
   public static boolean guide = true;
   public static boolean guideBottom = false;
   public static boolean throughWalls = true;
   public static boolean nearFade = true;
   public static boolean lookDetails = false;
   public static boolean clearDeathOnReach = false;
   /** Marker size in percent, 50..200. */
   public static int scale = 100;
   /** Label background opacity in percent, 0..100. */
   public static int bgOpacity = 70;
   /** Hide markers further than this many blocks; 0 = always show. */
   public static int maxDistance = 0;
   /** Waypoint the guide follows; empty = the closest one. */
   public static String trackedId = "";

   private WaypointStore() {
   }

   public static Path file() {
      return ModMenuPrefs.xclientDir().resolve("waypoints.json");
   }

   public static void tick() {
      long now = System.currentTimeMillis();
      if (now - lastReloadAt >= 400L) {
         lastReloadAt = now;
         reloadIfNeeded();
      }
   }

   public static List<Waypoint> all() {
      tick();
      return Collections.unmodifiableList(WAYPOINTS);
   }

   public static int addKeycode() {
      tick();
      return addKeycode > 0 ? addKeycode : 48;
   }

   public static void setAddKeycode(int uio) {
      addKeycode = uio > 0 ? uio : 48;
      save();
   }

   public static int deathKeep() {
      tick();
      return Math.max(1, Math.min(20, deathKeep));
   }

   public static void setDeathKeep(int n) {
      deathKeep = Math.max(1, Math.min(20, n));
      purgeDeathBeyondLimit();
      save();
   }

   // ------------------------------------------------------------- option setters

   /** Flips a boolean option by key and saves. Returns the new value. */
   public static boolean toggle(String key) {
      boolean next = !option(key);
      switch (key) {
         case "beam" -> beam = next;
         case "name" -> showName = next;
         case "distance" -> showDistance = next;
         case "coords" -> showCoords = next;
         case "icon" -> showIcon = next;
         case "arrows" -> arrows = next;
         case "guide" -> guide = next;
         case "guideBottom" -> guideBottom = next;
         case "walls" -> throughWalls = next;
         case "nearFade" -> nearFade = next;
         case "lookDetails" -> lookDetails = next;
         case "clearDeath" -> clearDeathOnReach = next;
         default -> {
            return next;
         }
      }

      save();
      return next;
   }

   public static boolean option(String key) {
      tick();
      return switch (key) {
         case "beam" -> beam;
         case "name" -> showName;
         case "distance" -> showDistance;
         case "coords" -> showCoords;
         case "icon" -> showIcon;
         case "arrows" -> arrows;
         case "guide" -> guide;
         case "guideBottom" -> guideBottom;
         case "walls" -> throughWalls;
         case "nearFade" -> nearFade;
         case "lookDetails" -> lookDetails;
         case "clearDeath" -> clearDeathOnReach;
         default -> false;
      };
   }

   public static void nudgeScale(int dir) {
      scale = Math.max(50, Math.min(200, scale + dir * 10));
      save();
   }

   public static void nudgeBgOpacity(int dir) {
      bgOpacity = Math.max(0, Math.min(100, bgOpacity + dir * 10));
      save();
   }

   public static void nudgeMaxDistance(int dir) {
      int idx = 0;
      for (int i = 0; i < RANGE_STEPS.length; i++) {
         if (RANGE_STEPS[i] == maxDistance) {
            idx = i;
         }
      }

      idx = Math.max(0, Math.min(RANGE_STEPS.length - 1, idx + dir));
      maxDistance = RANGE_STEPS[idx];
      save();
   }

   public static String maxDistanceLabel() {
      if (maxDistance <= 0) {
         return "Any";
      }

      return maxDistance >= 1000 ? (maxDistance / 1000) + (maxDistance % 1000 == 500 ? ".5" : "") + "k" : String.valueOf(maxDistance);
   }

   public static void setTracked(String id) {
      trackedId = id == null ? "" : id;
      save();
   }

   public static void resetOptions() {
      beam = true;
      showName = true;
      showDistance = true;
      showCoords = false;
      showIcon = true;
      arrows = true;
      guide = true;
      guideBottom = false;
      throughWalls = true;
      nearFade = true;
      lookDetails = false;
      clearDeathOnReach = false;
      scale = 100;
      bgOpacity = 70;
      maxDistance = 0;
      save();
   }

   // ------------------------------------------------------------- waypoints

   public static Waypoint byId(String id) {
      if (id == null) {
         return null;
      }

      for (Waypoint w : WAYPOINTS) {
         if (id.equals(w.id)) {
            return w;
         }
      }

      return null;
   }

   public static Waypoint addAt(double x, double y, double z, String dimension) {
      int n = (int)WAYPOINTS.stream().filter(wx -> !wx.death).count() + 1;
      Waypoint w = Waypoint.create("Waypoint " + n, nextColor(), x, y, z, dimension);
      WAYPOINTS.add(w);
      save();
      return w;
   }

   public static Waypoint addDeathAt(double x, double y, double z, String dimension) {
      int deathCount = (int)WAYPOINTS.stream().filter(wx -> wx.death).count();
      String name = deathCount == 0 ? "Death waypoint" : "Death " + (deathCount + 1);
      Waypoint w = Waypoint.createDeath(name, x, y, z, dimension);
      WAYPOINTS.add(w);
      purgeDeathBeyondLimit();
      renumberDeathNames();
      save();
      return w;
   }

   private static void purgeDeathBeyondLimit() {
      int keep = deathKeep();
      List<Waypoint> deaths = new ArrayList<>();

      for (Waypoint w : WAYPOINTS) {
         if (w.death) {
            deaths.add(w);
         }
      }

      if (deaths.size() > keep) {
         deaths.sort(Comparator.<Waypoint>comparingLong(w -> w.createdAt).reversed());

         for (int i = keep; i < deaths.size(); i++) {
            String id = deaths.get(i).id;
            WAYPOINTS.removeIf(w -> w.id.equals(id));
         }
      }
   }

   private static void renumberDeathNames() {
      List<Waypoint> deaths = new ArrayList<>();

      for (Waypoint w : WAYPOINTS) {
         if (w.death) {
            deaths.add(w);
         }
      }

      deaths.sort(Comparator.<Waypoint>comparingLong(wx -> wx.createdAt).reversed());

      for (int i = 0; i < deaths.size(); i++) {
         deaths.get(i).name = i == 0 ? "Death waypoint" : "Death " + (i + 1);
      }
   }

   public static void update(Waypoint wp) {
      if (wp != null) {
         Waypoint existing = byId(wp.id);
         if (existing == null) {
            WAYPOINTS.add(wp);
         } else {
            existing.name = wp.name;
            existing.color = Waypoint.normalizeColor(wp.color);
            existing.x = wp.x;
            existing.y = wp.y;
            existing.z = wp.z;
            existing.dimension = wp.dimension;
            existing.death = wp.death;
            existing.createdAt = wp.createdAt;
            existing.icon = WaypointIcons.normalize(wp.icon, wp.death);
            existing.hidden = wp.hidden;
         }

         save();
      }
   }

   public static void rename(String id, String name) {
      Waypoint w = byId(id);
      if (w != null) {
         String n = name == null ? "" : name.trim();
         if (n.isEmpty()) {
            n = w.death ? "Death waypoint" : "Waypoint";
         }

         if (n.length() > 24) {
            n = n.substring(0, 24);
         }

         w.name = n;
         save();
      }
   }

   public static void setColor(String id, String color) {
      Waypoint w = byId(id);
      if (w != null) {
         w.color = Waypoint.normalizeColor(color);
         save();
      }
   }

   public static void setIcon(String id, String icon) {
      Waypoint w = byId(id);
      if (w != null) {
         w.icon = WaypointIcons.normalize(icon, w.death);
         save();
      }
   }

   public static void setHidden(String id, boolean hidden) {
      Waypoint w = byId(id);
      if (w != null) {
         w.hidden = hidden;
         save();
      }
   }

   public static void moveTo(String id, double x, double y, double z, String dimension) {
      Waypoint w = byId(id);
      if (w != null) {
         w.x = x;
         w.y = y;
         w.z = z;
         w.dimension = dimension;
         save();
      }
   }

   public static void delete(String id) {
      WAYPOINTS.removeIf(w -> w.id.equals(id));
      if (id != null && id.equals(trackedId)) {
         trackedId = "";
      }

      save();
   }

   public static String dimensionId(Minecraft mc) {
      if (mc != null && mc.level != null) {
         ResourceKey<Level> key = mc.level.dimension();
         return key.identifier().toString();
      } else {
         return "minecraft:overworld";
      }
   }

   private static String nextColor() {
      long regular = WAYPOINTS.stream().filter(w -> !w.death).count();
      return COLOR_PRESETS[(int)(regular % 8)];
   }

   // ------------------------------------------------------------- file io

   private static void reloadIfNeeded() {
      try {
         Path path = file();
         long mt = Files.isRegularFile(path) ? Files.getLastModifiedTime(path).toMillis() : Long.MIN_VALUE;
         if (mt == lastMtime) {
            return;
         }

         lastMtime = mt;
         if (!Files.isRegularFile(path)) {
            WAYPOINTS.clear();
            addKeycode = 48;
            deathKeep = 3;
            return;
         }

         String raw = Files.readString(path, StandardCharsets.UTF_8);
         parse(raw);
      } catch (IOException e) {
         XClientHudClient.LOGGER.debug("Failed reading waypoints: {}", e.toString());
      }
   }

   private static void parse(String raw) {
      List<Waypoint> next = new ArrayList<>();
      Matcher keyM = Pattern.compile("\"addKeycode\"\\s*:\\s*(-?\\d+)").matcher(raw);
      addKeycode = keyM.find() ? Integer.parseInt(keyM.group(1)) : 48;
      if (addKeycode <= 0) {
         addKeycode = 48;
      }

      Matcher keepM = Pattern.compile("\"deathKeep\"\\s*:\\s*(-?\\d+)").matcher(raw);
      deathKeep = keepM.find() ? Integer.parseInt(keepM.group(1)) : 3;
      if (deathKeep < 1) {
         deathKeep = 3;
      }

      Matcher optM = Pattern.compile("\"options\"\\s*:\\s*\\{([^{}]*)}", 32).matcher(raw);
      String opts = optM.find() ? optM.group(1) : "";
      beam = bool(opts, "beam", true);
      showName = bool(opts, "name", true);
      showDistance = bool(opts, "distance", true);
      showCoords = bool(opts, "coords", false);
      showIcon = bool(opts, "icon", true);
      arrows = bool(opts, "arrows", true);
      guide = bool(opts, "guide", true);
      guideBottom = bool(opts, "guideBottom", false);
      throughWalls = bool(opts, "throughWalls", true);
      nearFade = bool(opts, "nearFade", true);
      lookDetails = bool(opts, "lookDetails", false);
      clearDeathOnReach = bool(opts, "clearDeathOnReach", false);
      scale = Math.max(50, Math.min(200, (int)num(opts, "scale", 100)));
      bgOpacity = Math.max(0, Math.min(100, (int)num(opts, "bgOpacity", 70)));
      maxDistance = Math.max(0, (int)num(opts, "maxDistance", 0));
      trackedId = str(opts, "tracked", "");

      Matcher arr = Pattern.compile("\"waypoints\"\\s*:\\s*\\[(.*?)]", 32).matcher(raw);
      String body = arr.find() ? arr.group(1) : "";
      Matcher obj = Pattern.compile("\\{([^{}]*)}", 32).matcher(body);

      while (obj.find()) {
         String block = obj.group(1);
         String id = str(block, "id", "");
         String name = str(block, "name", "Waypoint");
         String color = str(block, "color", "#a855f7");
         String dim = str(block, "dimension", "minecraft:overworld");
         double x = num(block, "x", 0.0);
         double y = num(block, "y", 64.0);
         double z = num(block, "z", 0.0);
         boolean death = bool(block, "death", name.toLowerCase(Locale.ROOT).startsWith("death"));
         long createdAt = (long)num(block, "createdAt", System.currentTimeMillis());
         if (!id.isBlank()) {
            Waypoint w = new Waypoint(id, name, color, x, y, z, dim, death, createdAt);
            w.icon = WaypointIcons.normalize(str(block, "icon", ""), death);
            w.hidden = bool(block, "hidden", false);
            next.add(w);
         }
      }

      WAYPOINTS.clear();
      WAYPOINTS.addAll(next);
   }

   private static String str(String block, String key, String fallback) {
      Matcher m = Pattern.compile("\"" + key + "\"\\s*:\\s*\"((?:\\\\.|[^\"\\\\])*)\"").matcher(block);
      return !m.find() ? fallback : m.group(1).replace("\\\"", "\"").replace("\\\\", "\\");
   }

   private static double num(String block, String key, double fallback) {
      Matcher m = Pattern.compile("\"" + key + "\"\\s*:\\s*(-?\\d+(?:\\.\\d+)?(?:[eE][-+]?\\d+)?)").matcher(block);
      if (!m.find()) {
         return fallback;
      }

      try {
         return Double.parseDouble(m.group(1));
      } catch (NumberFormatException e) {
         return fallback;
      }
   }

   private static boolean bool(String block, String key, boolean fallback) {
      Matcher m = Pattern.compile("\"" + key + "\"\\s*:\\s*(true|false)").matcher(block);
      return !m.find() ? fallback : Boolean.parseBoolean(m.group(1));
   }

   private static synchronized void save() {
      try {
         Path path = file();
         Files.createDirectories(path.getParent());
         StringBuilder sb = new StringBuilder();
         sb.append("{\n");
         sb.append("  \"addKeycode\": ").append(addKeycode).append(",\n");
         sb.append("  \"deathKeep\": ").append(Math.max(1, Math.min(20, deathKeep))).append(",\n");
         sb.append("  \"options\": {\n");
         sb.append("    \"beam\": ").append(beam).append(",\n");
         sb.append("    \"name\": ").append(showName).append(",\n");
         sb.append("    \"distance\": ").append(showDistance).append(",\n");
         sb.append("    \"coords\": ").append(showCoords).append(",\n");
         sb.append("    \"icon\": ").append(showIcon).append(",\n");
         sb.append("    \"arrows\": ").append(arrows).append(",\n");
         sb.append("    \"guide\": ").append(guide).append(",\n");
         sb.append("    \"guideBottom\": ").append(guideBottom).append(",\n");
         sb.append("    \"throughWalls\": ").append(throughWalls).append(",\n");
         sb.append("    \"nearFade\": ").append(nearFade).append(",\n");
         sb.append("    \"lookDetails\": ").append(lookDetails).append(",\n");
         sb.append("    \"clearDeathOnReach\": ").append(clearDeathOnReach).append(",\n");
         sb.append("    \"scale\": ").append(scale).append(",\n");
         sb.append("    \"bgOpacity\": ").append(bgOpacity).append(",\n");
         sb.append("    \"maxDistance\": ").append(maxDistance).append(",\n");
         sb.append("    \"tracked\": \"").append(esc(trackedId)).append("\"\n");
         sb.append("  },\n");
         sb.append("  \"waypoints\": [\n");

         for (int i = 0; i < WAYPOINTS.size(); i++) {
            Waypoint w = WAYPOINTS.get(i);
            sb.append("    {\n");
            sb.append("      \"id\": \"").append(esc(w.id)).append("\",\n");
            sb.append("      \"name\": \"").append(esc(w.name)).append("\",\n");
            sb.append("      \"color\": \"").append(esc(w.color)).append("\",\n");
            sb.append("      \"icon\": \"").append(esc(w.icon)).append("\",\n");
            sb.append("      \"hidden\": ").append(w.hidden).append(",\n");
            sb.append("      \"x\": ").append(fmt(w.x)).append(",\n");
            sb.append("      \"y\": ").append(fmt(w.y)).append(",\n");
            sb.append("      \"z\": ").append(fmt(w.z)).append(",\n");
            sb.append("      \"dimension\": \"").append(esc(w.dimension)).append("\",\n");
            sb.append("      \"death\": ").append(w.death).append(",\n");
            sb.append("      \"createdAt\": ").append(w.createdAt).append("\n");
            sb.append("    }");
            if (i < WAYPOINTS.size() - 1) {
               sb.append(',');
            }

            sb.append('\n');
         }

         sb.append("  ]\n");
         sb.append("}\n");
         Files.writeString(path, sb.toString(), StandardCharsets.UTF_8);
         lastMtime = Files.getLastModifiedTime(path).toMillis();
      } catch (IOException e) {
         XClientHudClient.LOGGER.warn("Failed writing waypoints: {}", e.toString());
      }
   }

   private static String esc(String s) {
      return s == null ? "" : s.replace("\\", "\\\\").replace("\"", "\\\"");
   }

   private static String fmt(double v) {
      return Math.rint(v) == v ? Integer.toString((int)v) : String.format(Locale.ROOT, "%.2f", v);
   }

   public static int addGlfwKey() {
      return MenuKeyCodes.toGlfw(addKeycode());
   }

   public static boolean isDefaultAddKey(int glfw) {
      return glfw == InputConstants.KEY_B;
   }
}
