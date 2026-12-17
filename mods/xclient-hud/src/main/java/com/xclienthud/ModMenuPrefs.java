package com.xclienthud;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.HashMap;
import java.util.Locale;
import java.util.Map;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

public final class ModMenuPrefs {
   private static final long RELOAD_MS = 350L;
   private static long lastReloadAt;
   private static long lastModMenuMtime = Long.MIN_VALUE;
   private static long lastAppearanceMtime = Long.MIN_VALUE;
   private static String cachedRaw = "";
   private static final Map<String, Boolean> FLAGS = new HashMap<>();
   private static final Map<String, Integer> INTS = new HashMap<>();
   private static final Map<String, Double> DOUBLES = new HashMap<>();
   private static String crosshairStyle = "cross";
   private static String crosshairColor = "accent";
   private static int crosshairSize = 16;
   private static int crosshairGap = 4;
   private static int crosshairThickness = 2;
   private static boolean crosshairOutline = true;
   private static boolean crosshairDot = false;
   private static boolean crosshairShowInF5 = true;
   private static boolean crosshairDynamic = true;
   private static boolean adjusting = false;
   private static String adjustTarget = "";
   private static int menuKeycode = 54;
   private static int accentArgb = -5745161;
   private static boolean militaryTime = false;
   private static long sessionStartMs = 0L;
   private static String crystalColor = "#ffffff";
   private static String crystalSound = "bubble";
   private static String crystalSoundFile = "";

   private ModMenuPrefs() {
   }

   public static Path xclientDir() {
      String appData = System.getenv("APPDATA");
      if (appData == null || appData.isBlank()) {
         appData = System.getProperty("user.home", ".");
      }

      return Path.of(appData, ".xclient");
   }

   public static void tick() {
      long now = System.currentTimeMillis();
      if (now - lastReloadAt >= 350L) {
         lastReloadAt = now;
         reloadIfNeeded();
      }
   }

   public static boolean on(String id) {
      return Boolean.TRUE.equals(FLAGS.get(id));
   }

   /** Per-HUD display options (see HudOptions), read lazily from mod-menu.json. */
   private static final java.util.Map<String, Boolean> OPTS = new java.util.concurrent.ConcurrentHashMap<>();

   public static boolean opt(String key, boolean fallback) {
      Boolean v = OPTS.get(key);
      if (v == null) {
         v = matchBool("\"" + java.util.regex.Pattern.quote(key) + "\"\\s*:\\s*(true|false)", fallback);
         OPTS.put(key, v);
      }

      return v;
   }

   public static void setOpt(String key, boolean value) {
      OPTS.put(key, value);
      writeBool(key, value);
      touchModMenuMtime();
   }

   /** Text settings (colors, name styles) stored in mod-menu.json as "key": "value". */
   private static final Map<String, String> STRS = new HashMap<>();

   public static String strPref(String key, String fallback) {
      String v = STRS.get(key);
      if (v == null) {
         v = matchString("\"" + java.util.regex.Pattern.quote(key) + "\"\\s*:\\s*\"([^\"]*)\"", fallback);
         STRS.put(key, v);
      }

      return v;
   }

   public static void setStrPref(String key, String value) {
      STRS.put(key, value);
      writeQuoted(key, value);
      touchModMenuMtime();
   }

   /** Starred modules, saved as "a,b,c" in mod-menu.json. */
   public static boolean isFavorite(String id) {
      return ("," + strPref("favorite_modules", "") + ",").contains("," + id + ",");
   }

   public static void toggleFavorite(String id) {
      java.util.LinkedHashSet<String> ids = new java.util.LinkedHashSet<>(java.util.Arrays.asList(strPref("favorite_modules", "").split(",")));
      ids.remove("");
      if (!ids.remove(id)) {
         ids.add(id);
      }
      setStrPref("favorite_modules", String.join(",", ids));
   }

   public static int intPref(String key, int fallback) {
      Integer v = INTS.get(key);
      return v != null ? v : fallback;
   }

   public static double doublePref(String key, double fallback) {
      Double v = DOUBLES.get(key);
      return v != null ? v : fallback;
   }

   public static String crosshairStyle() {
      return crosshairStyle;
   }

   public static String crosshairColor() {
      return crosshairColor;
   }

   public static int crosshairSize() {
      return crosshairSize;
   }

   public static int crosshairGap() {
      return crosshairGap;
   }

   public static int crosshairThickness() {
      return crosshairThickness;
   }

   public static boolean crosshairOutline() {
      return crosshairOutline;
   }

   public static boolean crosshairDot() {
      return crosshairDot;
   }

   public static boolean crosshairShowInF5() {
      return crosshairShowInF5;
   }

   public static boolean crosshairDynamic() {
      return crosshairDynamic;
   }

   public static int accentArgb() {
      return accentArgb;
   }

   public static boolean militaryTime() {
      return militaryTime;
   }

   public static long sessionStartMs() {
      return sessionStartMs;
   }

   public static boolean adjusting() {
      return adjusting;
   }

   public static String adjustTarget() {
      return adjustTarget == null ? "" : adjustTarget;
   }

   public static int menuKeycode() {
      return menuKeycode;
   }

   public static boolean motionBlur() {
      return Boolean.TRUE.equals(FLAGS.get("motionBlur"));
   }

   public static int motionBlurStrength() {
      return clamp(intPref("motionBlurStrength", 5), 1, 10);
   }

   /** Flips an on/off setting and saves it, like a tile toggle in the menu. */
   public static void setFlag(String id, boolean value) {
      FLAGS.put(id, value);
      writeBool(id, value);
      touchModMenuMtime();
   }

   public static void setMotionBlur(boolean value) {
      FLAGS.put("motionBlur", value);
      writeBool("motionBlur", value);
      touchModMenuMtime();
   }

   public static void setMotionBlurStrength(int value) {
      int v = clamp(value, 1, 10);
      INTS.put("motionBlurStrength", v);
      writeInt("motionBlurStrength", v);
      touchModMenuMtime();
   }

   public static int slowSwingSpeed() {
      return clamp(intPref("slowSwingSpeed", 10), 1, 20);
   }

   public static void setSlowSwingSpeed(int value) {
      int v = clamp(value, 1, 20);
      INTS.put("slowSwingSpeed", v);
      writeInt("slowSwingSpeed", v);
      touchModMenuMtime();
   }

   public static String crystalColor() {
      return crystalColor != null && !crystalColor.isBlank() ? crystalColor : "#ffffff";
   }

   public static int crystalTintArgb() {
      if (opt("crystal_rainbow", false)) {
         float hue = (System.currentTimeMillis() % 6000L) / 6000.0F;
         return 0xFF000000 | java.awt.Color.HSBtoRGB(hue, 0.55F, 1.0F) & 0xFFFFFF;
      }
      return resolveColor(crystalColor());
   }

   /** Sound style: soft (default), classic (the old bubble pops), vanilla, or custom (your .ogg for crystals). */
   public static String crystalSound() {
      String s = crystalSound != null && !crystalSound.isBlank() ? crystalSound : "soft";
      return "bubble".equals(s) ? "soft" : s;
   }

   /** What plays for each kind ("crystal" or "anchor"): xclient, vanilla or mute. */
   public static String popFor(String kind) {
      String v = strPref("crystalSnd_" + kind, "xclient");
      return "vanilla".equals(v) || "mute".equals(v) ? v : "xclient";
   }

   public static void setPopFor(String kind, String value) {
      setStrPref("crystalSnd_" + kind, value);
   }

   /** Pop volume in percent (10–100). */
   public static int crystalVolume() {
      return clamp(intPref("crystalVolume", 80), 10, 100);
   }

   /** Pop pitch in percent (50–150). */
   public static int crystalPitch() {
      return clamp(intPref("crystalPitch", 100), 50, 150);
   }

   /** Crystal spin / bob speed in percent (0–300). */
   public static int crystalSpin() {
      return clamp(intPref("crystalSpin", 100), 0, 300);
   }

   public static void setCrystalInt(String key, int value) {
      writeInt(key, value);
      touchModMenuMtime();
   }

   public static String crystalSoundFile() {
      return crystalSoundFile == null ? "" : crystalSoundFile;
   }

   public static boolean customPops() {
      return on("crystal") && !"vanilla".equals(crystalSound());
   }

   public static void setCrystalColor(String color) {
      String next = color != null && !color.isBlank() ? color.trim().toLowerCase(Locale.ROOT) : "#ffffff";
      if (!next.startsWith("#") || next.length() != 7) {
         next = "#ffffff";
      }

      crystalColor = next;
      writeQuoted("crystalColor", next);
      touchModMenuMtime();
   }

   public static void setCrystalSound(String mode, String fileName) {
      String m = mode == null ? "soft" : mode.toLowerCase(Locale.ROOT);
      if (!m.equals("vanilla") && !m.equals("custom") && !m.equals("classic")) {
         m = "soft";
      }

      crystalSound = m;
      crystalSoundFile = fileName == null ? "" : fileName;
      writeQuoted("crystalSound", crystalSound);
      writeQuoted("crystalSoundFile", crystalSoundFile);
      touchModMenuMtime();
   }

   public static int fullbrightStrength() {
      return clamp(intPref("fullbrightStrength", 10), 1, 20);
   }

   public static void setFullbrightStrength(int value) {
      int v = clamp(value, 1, 20);
      INTS.put("fullbrightStrength", v);
      writeInt("fullbrightStrength", v);
      touchModMenuMtime();
   }

   /** Saturation in 10% steps: 0 = grey, 10 = unchanged, 20 = double. */
   public static int saturationLevel() {
      return clamp(intPref("saturationLevel", 13), 0, 20);
   }

   public static void setSaturationLevel(int value) {
      int v = clamp(value, 0, 20);
      INTS.put("saturationLevel", v);
      writeInt("saturationLevel", v);
      touchModMenuMtime();
   }

   public static void setAdjusting(boolean value) {
      adjusting = value;
      writeBool("adjusting", value);
      touchModMenuMtime();
   }

   /** Turning the Hitboxes module on also shows hitboxes (like pressing F3+B); turning it off only drops the color. */
   private static void showVanillaHitboxes() {
      try {
         net.minecraft.client.Minecraft mc = net.minecraft.client.Minecraft.getInstance();
         if (mc != null && mc.debugEntries != null
               && !mc.debugEntries.isCurrentlyEnabled(net.minecraft.client.gui.components.debug.DebugScreenEntries.ENTITY_HITBOXES)) {
            mc.debugEntries.toggleStatus(net.minecraft.client.gui.components.debug.DebugScreenEntries.ENTITY_HITBOXES);
         }
      } catch (Throwable ignored) {
         /* not in game yet */
      }
   }

   public static void setEnabled(String id, boolean value) {
      if (id != null && !id.isBlank()) {
         FLAGS.put(id, value);
         writeBool(id, value);
         if (value && "always_day".equals(id)) {
            FLAGS.put("always_night", false);
            writeBool("always_night", false);
         } else if (value && "always_night".equals(id)) {
            FLAGS.put("always_day", false);
            writeBool("always_day", false);
         } else if (value && "hitboxes".equals(id)) {
            showVanillaHitboxes();
         }

         touchModMenuMtime();
      }
   }

   public static void setMenuKeycode(int uiohookKeycode) {
      menuKeycode = uiohookKeycode > 0 ? uiohookKeycode : 54;
      writeInt("menuKeycode", menuKeycode);
      touchModMenuMtime();
   }

   /** Extra crosshair options, stored as their own keys so the launcher's crosshairPrefs block is untouched. */
   public static int crosshairOpacity() {
      try {
         int v = Integer.parseInt(strPref("crosshair_opacity", "100"));
         // Below 10% the crosshair is invisible (an old 0 hid it once Invert was off): treat that as full.
         return v < 10 ? 100 : clamp(v, 10, 100);
      } catch (NumberFormatException e) {
         return 100;
      }
   }

   public static void setCrosshairOpacity(int value) {
      setStrPref("crosshair_opacity", String.valueOf(clamp(value, 10, 100)));
   }

   public static String crosshairOutlineColor() {
      return strPref("crosshair_outline_color", "#000000");
   }

   public static void setCrosshairOutlineColor(String c) {
      setStrPref("crosshair_outline_color", c);
   }

   public static void setCrosshairStyle(String style) {
      String s = style == null ? "cross" : style.toLowerCase(Locale.ROOT);
      if (!s.equals("dot") && !s.equals("circle") && !s.equals("crossdot") && !s.equals("box") && !s.equals("arrow") && !s.equals("tshape") && !s.equals("xcross") && !s.equals("plus")) {
         s = "cross";
      }

      if (s.equals("plus")) {
         s = "cross";
      }

      crosshairStyle = s;
      writeCrosshairPrefs();
   }

   public static void setCrosshairColor(String color) {
      crosshairColor = color != null && !color.isBlank() ? color : "accent";
      writeCrosshairPrefs();
   }

   public static void setCrosshairSize(int size) {
      crosshairSize = clamp(size, 0, 48);
      writeCrosshairPrefs();
   }

   public static void setCrosshairGap(int gap) {
      crosshairGap = clamp(gap, 0, 24);
      writeCrosshairPrefs();
   }

   public static void setCrosshairThickness(int thickness) {
      crosshairThickness = clamp(thickness, 0, 8);
      writeCrosshairPrefs();
   }

   public static void setCrosshairOutline(boolean outline) {
      crosshairOutline = outline;
      writeCrosshairPrefs();
   }

   public static void setCrosshairDot(boolean dot) {
      crosshairDot = dot;
      writeCrosshairPrefs();
   }

   public static void setCrosshairShowInF5(boolean show) {
      crosshairShowInF5 = show;
      writeCrosshairPrefs();
   }

   public static void setCrosshairDynamic(boolean dynamic) {
      crosshairDynamic = dynamic;
      writeCrosshairPrefs();
   }

   private static synchronized void writeCrosshairPrefs() {
      String block = "\"crosshairPrefs\": {\n    \"style\": \""
         + crosshairStyle
         + "\",\n    \"color\": \""
         + crosshairColor
         + "\",\n    \"size\": "
         + crosshairSize
         + ",\n    \"gap\": "
         + crosshairGap
         + ",\n    \"thickness\": "
         + crosshairThickness
         + ",\n    \"outline\": "
         + crosshairOutline
         + ",\n    \"dot\": "
         + crosshairDot
         + ",\n    \"showInF5\": "
         + crosshairShowInF5
         + ",\n    \"dynamic\": "
         + crosshairDynamic
         + "\n  }";
      mutateModMenu(
         raw -> {
            Pattern p = Pattern.compile("\"crosshairPrefs\"\\s*:\\s*\\{[^}]*\\}", 32);
            Matcher m = p.matcher(raw);
            return m.find()
               ? m.replaceFirst(Matcher.quoteReplacement(block))
               : upsertTopLevel(
                  raw,
                  "crosshairPrefs",
                  "{\n    \"style\": \""
                     + crosshairStyle
                     + "\",\n    \"color\": \""
                     + crosshairColor
                     + "\",\n    \"size\": "
                     + crosshairSize
                     + ",\n    \"gap\": "
                     + crosshairGap
                     + ",\n    \"thickness\": "
                     + crosshairThickness
                     + ",\n    \"outline\": "
                     + crosshairOutline
                     + ",\n    \"dot\": "
                     + crosshairDot
                     + ",\n    \"showInF5\": "
                     + crosshairShowInF5
                     + ",\n    \"dynamic\": "
                     + crosshairDynamic
                     + "\n  }"
               );
         }
      );
      touchModMenuMtime();
   }

   public static void setPanelPos(HudPanel panel, int x, int y) {
      if (panel != null) {
         INTS.put(panel.xKey, x);
         INTS.put(panel.yKey, y);
         if (panel.tip) {
            writeTipPos(panel.id, x, y);
         } else {
            writeInt(panel.xKey, x);
            writeInt(panel.yKey, y);
         }

         touchModMenuMtime();
      }
   }

   public static double hudScale() {
      return clampD(doublePref("hudScale", 1.0), 0.5, 2.0);
   }

   public static void setHudScale(double scale) {
      double snapped = Math.round(clampD(scale, 0.5, 2.0) * 20.0) / 20.0;
      writeDouble("hudScale", snapped);
      touchModMenuMtime();
   }

   public static void nudgeHudScale(int direction) {
      setHudScale(hudScale() + direction * 0.05);
   }

   /** Size of the Right Shift menu only; the HUD uses {@link #hudScale()}. */
   public static double menuScale() {
      return clampD(doublePref("menuScale", 1.0), 0.5, 1.5);
   }

   public static void setMenuScale(double scale) {
      double snapped = Math.round(clampD(scale, 0.5, 1.5) * 20.0) / 20.0;
      writeDouble("menuScale", snapped);
      touchModMenuMtime();
   }

   public static void nudgeMenuScale(int direction) {
      setMenuScale(menuScale() + direction * 0.05);
   }

   /** Background opacity of the Right Shift menu (1 = solid). */
   public static double menuOpacity() {
      return clampD(doublePref("menuOpacity", 1.0), 0.3, 1.0);
   }

   public static void nudgeMenuOpacity(int direction) {
      writeDouble("menuOpacity", Math.round(clampD(menuOpacity() + direction * 0.05, 0.3, 1.0) * 20.0) / 20.0);
      touchModMenuMtime();
   }

   /** Opacity of the menu's pixel icons (1 = full white). */
   public static double iconOpacity() {
      return clampD(doublePref("iconOpacity", 1.0), 0.2, 1.0);
   }

   public static void nudgeIconOpacity(int direction) {
      writeDouble("iconOpacity", Math.round(clampD(iconOpacity() + direction * 0.05, 0.2, 1.0) * 20.0) / 20.0);
      touchModMenuMtime();
   }

   public static float panelScale(String id) {
      double global = clampD(doublePref("hudScale", 1.0), 0.5, 2.0);
      double mod = clampD(doublePref(id + "Scale", 1.0), 0.5, 2.0);
      // Floor is global min × module min. A 0.5 floor pinned any element already sized to 50% in
      // Edit HUD, so the HUD Scale setting stopped moving it in either direction.
      return (float)clampD(global * mod, 0.25, 4.0);
   }

   public static float panelBgOpacity(String id, double fallback) {
      Double specific = DOUBLES.get(id + "Opacity");
      if (specific != null) {
         return (float)clampD(specific, 0.0, 1.0);
      }

      Double global = DOUBLES.get("hudBgOpacity");
      return global != null ? (float)clampD(global, 0.0, 1.0) : (float)clampD(fallback, 0.0, 1.0);
   }

   public static void setPanelScale(String id, double scale) {
      if (id != null && !id.isBlank()) {
         double v = clampD(scale, 0.5, 2.0);
         DOUBLES.put(id + "Scale", v);
         writeDouble(id + "Scale", v);
         touchModMenuMtime();
      }
   }

   public static void setPanelBgOpacity(String id, double opacity) {
      if (id != null && !id.isBlank()) {
         double v = clampD(opacity, 0.0, 1.0);
         DOUBLES.put(id + "Opacity", v);
         writeDouble(id + "Opacity", v);
         touchModMenuMtime();
      }
   }

   private static void touchModMenuMtime() {
      try {
         Path modMenu = xclientDir().resolve("mod-menu.json");
         if (Files.isRegularFile(modMenu)) {
            lastModMenuMtime = Files.getLastModifiedTime(modMenu).toMillis();
         }
      } catch (IOException var1) {
      }
   }

   public static int resolveColor(String colorSpec) {
      if (colorSpec != null && !colorSpec.isBlank() && !colorSpec.equalsIgnoreCase("accent")) {
         String c = colorSpec.trim();
         if (c.startsWith("#") && c.length() == 7) {
            try {
               return 0xFF000000 | Integer.parseInt(c.substring(1), 16);
            } catch (NumberFormatException var3) {
            }
         }

         return -1;
      } else {
         return accentArgb;
      }
   }

   public static int resolveX(int storedX, int guiW, int panelW, int defaultX) {
      if (storedX < 0) {
         return defaultX < 0 ? Math.max(4, guiW - panelW - 8) : defaultX;
      } else if (storedX > guiW - 2) {
         return defaultX < 0 ? Math.max(4, guiW - panelW - 8) : Math.min(defaultX, Math.max(0, guiW - panelW));
      } else {
         return Math.min(storedX, Math.max(0, guiW - panelW));
      }
   }

   public static int resolveY(int storedY, int guiH, int panelH, int defaultY) {
      if (storedY < 0) {
         return defaultY < 0 ? Math.max(4, guiH - panelH - 8) : defaultY;
      } else if (storedY > guiH - 2) {
         return defaultY < 0 ? Math.max(4, guiH - panelH - 8) : Math.min(defaultY, Math.max(0, guiH - panelH));
      } else {
         return Math.min(storedY, Math.max(0, guiH - panelH));
      }
   }

   private static void reloadIfNeeded() {
      Path modMenu = xclientDir().resolve("mod-menu.json");
      Path appearance = xclientDir().resolve("appearance.json");
      Path session = xclientDir().resolve("hud-session.json");

      try {
         long mm = Files.isRegularFile(modMenu) ? Files.getLastModifiedTime(modMenu).toMillis() : Long.MIN_VALUE;
         long am = Files.isRegularFile(appearance) ? Files.getLastModifiedTime(appearance).toMillis() : Long.MIN_VALUE;
         boolean changed = mm != lastModMenuMtime || am != lastAppearanceMtime;
         if (!changed && sessionStartMs > 0L) {
            return;
         }

         lastModMenuMtime = mm;
         lastAppearanceMtime = am;
         if (Files.isRegularFile(modMenu)) {
            cachedRaw = Files.readString(modMenu, StandardCharsets.UTF_8);
         } else {
            cachedRaw = "";
         }

         parseFlags();
         parseLayout();
         parseCrosshair();
         parseAccent(appearance);
         parseSession(session);
         adjusting = matchBool("\"adjusting\"\\s*:\\s*(true|false)", false);
         adjustTarget = matchString("\"adjustTarget\"\\s*:\\s*\"([^\"]*)\"", "");
         int mk = (int)Math.round(matchNumber("\"menuKeycode\"\\s*:\\s*(-?\\d+(?:\\.\\d+)?)", 54.0));
         menuKeycode = mk > 0 ? mk : 54;
         crystalColor = matchString("\"crystalColor\"\\s*:\\s*\"([^\"]*)\"", "#ffffff");
         crystalSound = matchString("\"crystalSound\"\\s*:\\s*\"([^\"]*)\"", "bubble");
         crystalSoundFile = matchString("\"crystalSoundFile\"\\s*:\\s*\"([^\"]*)\"", "");
      } catch (IOException e) {
         XClientHudClient.LOGGER.debug("Failed reading X Client prefs: {}", e.toString());
      }
   }

   private static void parseFlags() {
      String[] ids = new String[]{
         "fps",
         "armor",
         "keystrokes",
         "compass",
         "clock",
         "session",
         "coords",
         "ping",
         "potions",
         "crosshair",
         "direction",
         "waypoints",
         "death_waypoints",
         "chat_keys",
         "motionBlur",
         "fullbright",
         "slow_swing",
         "viewmodel",
         "toggle_sprint",
         "memory",
         "hide_health",
         "hide_hunger",
         "always_day",
         "always_night",
         "crystal",
         "saturation",
         "reach",
         "combo",
         "speed",
         "server",
         "day",
         "no_hurt_cam",
         "clear_weather",
         "no_fov_effects",
         "items",
         "cooldowns",
         "target",
         "totem_pops",
         "pearl_timer",
         "pack",
         "food",
         "custom_pause",
         "menu_key",
         "text_outline",
         "inventory_logo",
         "media_player",
         "crystal_optimizer",
         "anchor_optimizer",
         "glass_mode",
         "zoom",
         "hitboxes",
         "chunk_borders",
         "toggle_sneak",
         "low_fire",
         "clear_water",
         "no_vignette",
         "hit_color",
         "freelook",
         "no_fog",
         "no_hand_dip",
         "no_hand_sway",
         "self_nametag",
         "block_outline",
         "low_health_warning",
         "tnt_countdown",
         "biome",
         "snaplook",
         "no_water_overlay",
         "hide_boss_bars",
         "hide_scoreboard",
         "hide_titles",
         "chat_timestamps",
         "particle_limiter",
         "particle_editor",
         "replay",
         "cps",
         "pot_counter",
         "inventory",
         "flight_speed",
         "auto_reconnect",
         "stretched_res"
      };
      FLAGS.clear();
      OPTS.clear();
      STRS.clear();

      for (String id : ids) {
         // Everything that changes how the game looks, sounds or feels starts off; the player turns it on.
         boolean fallback = "custom_pause".equals(id) || "menu_key".equals(id) || "inventory_logo".equals(id) || "media_player".equals(id);
         FLAGS.put(id, matchBool("\"" + id + "\"\\s*:\\s*(true|false)", fallback));
      }
   }

   private static synchronized void writeQuoted(String key, String value) {
      String escaped = (value == null ? "" : value).replace("\\", "\\\\").replace("\"", "\\\"");
      mutateModMenu(raw -> upsertTopLevel(raw, key, "\"" + escaped + "\""));
   }

   private static synchronized void writeBool(String key, boolean value) {
      mutateModMenu(raw -> upsertTopLevel(raw, key, value ? "true" : "false"));
   }

   private static synchronized void writeInt(String key, int value) {
      mutateModMenu(raw -> upsertTopLevel(raw, key, Integer.toString(value)));
      INTS.put(key, value);
   }

   private static synchronized void writeDouble(String key, double value) {
      String lit = trimDouble(value);
      mutateModMenu(raw -> upsertTopLevel(raw, key, lit));
      DOUBLES.put(key, value);
   }

   private static String trimDouble(double value) {
      return Math.rint(value) == value ? Integer.toString((int)value) : String.format(Locale.ROOT, "%.3f", value).replaceAll("0+$", "").replaceAll("\\.$", "");
   }

   private static synchronized void writeTipPos(String id, int x, int y) {
      mutateModMenu(raw -> {
         String tipBlock = "\"" + id + "\": {\n      \"x\": " + x + ",\n      \"y\": " + y + "\n    }";
         Pattern tipPos = Pattern.compile("\"tipPos\"\\s*:\\s*\\{", 2);
         Matcher tipPosM = tipPos.matcher(raw);
         if (!tipPosM.find()) {
            String insert = ",\n  \"tipPos\": {\n    " + tipBlock + "\n  }";
            int brace = raw.lastIndexOf(125);
            return brace >= 0 ? raw.substring(0, brace) + insert + "\n" + raw.substring(brace) : raw;
         }

         Pattern entry = Pattern.compile("\"" + id + "\"\\s*:\\s*\\{[^}]*\\}", 34);
         Matcher entryM = entry.matcher(raw);
         if (entryM.find()) {
            return entryM.replaceFirst(Matcher.quoteReplacement(tipBlock));
         }

         int open = tipPosM.end() - 1;
         return raw.substring(0, open + 1) + "\n    " + tipBlock + "," + raw.substring(open + 1);
      });
      INTS.put(id + "X", x);
      INTS.put(id + "Y", y);
   }

   private static void mutateModMenu(ModMenuPrefs.Mutator mutator) {
      try {
         Path modMenu = xclientDir().resolve("mod-menu.json");
         Files.createDirectories(xclientDir());
         String raw = Files.isRegularFile(modMenu) ? Files.readString(modMenu, StandardCharsets.UTF_8) : "{\n}";
         if (raw.isBlank()) {
            raw = "{\n}";
         }

         String next = mutator.apply(raw);
         if (next != null && !next.equals(raw)) {
            Files.writeString(modMenu, next, StandardCharsets.UTF_8);
            cachedRaw = next;
         }
      } catch (IOException e) {
         XClientHudClient.LOGGER.warn("Failed writing X Client prefs: {}", e.toString());
      }
   }

   /**
    * Sets {@code key} on the root object only. A plain regex also hit nested keys, so toggling
    * "server" rewrote {@code tipPos.server: {...}} to {@code false} and broke the whole file.
    */
   private static String upsertTopLevel(String raw, String key, String literalValue) {
      String replacement = "\"" + key + "\": " + literalValue;
      int[] span = topLevelValueSpan(raw, key);
      if (span != null) {
         return raw.substring(0, span[0]) + replacement + raw.substring(span[1]);
      }

      int brace = raw.lastIndexOf(125);
      if (brace < 0) {
         return "{\n  " + replacement + "\n}\n";
      }

      String before = raw.substring(0, brace).stripTrailing();
      if (!before.endsWith("{") && !before.endsWith(",")) {
         before = before + ",";
      }

      return before + "\n  " + replacement + "\n" + raw.substring(brace);
   }

   /** [start of the "key" token, end of its value] for a key directly on the root object, else null. */
   private static int[] topLevelValueSpan(String raw, String key) {
      String token = "\"" + key + "\"";
      int depth = 0;
      int n = raw.length();
      for (int i = 0; i < n; i++) {
         char c = raw.charAt(i);
         if (c == '"') {
            if (depth == 1 && raw.startsWith(token, i)) {
               int j = skipWs(raw, i + token.length());
               if (j < n && raw.charAt(j) == ':') {
                  int vs = skipWs(raw, j + 1);
                  int ve = valueEnd(raw, vs);
                  return ve < 0 ? null : new int[]{i, ve};
               }
            }
            i = stringEnd(raw, i);
            if (i < 0) {
               return null;
            }
         } else if (c == '{' || c == '[') {
            depth++;
         } else if (c == '}' || c == ']') {
            depth--;
         }
      }

      return null;
   }

   private static int skipWs(String s, int i) {
      while (i < s.length() && Character.isWhitespace(s.charAt(i))) {
         i++;
      }
      return i;
   }

   /** Index of the closing quote of the string opening at {@code i}, or -1. */
   private static int stringEnd(String s, int i) {
      for (int k = i + 1; k < s.length(); k++) {
         char c = s.charAt(k);
         if (c == '\\') {
            k++;
         } else if (c == '"') {
            return k;
         }
      }
      return -1;
   }

   /** Exclusive end of the JSON value starting at {@code i} (scalar, string, object or array). */
   private static int valueEnd(String s, int i) {
      if (i >= s.length()) {
         return -1;
      }
      char c = s.charAt(i);
      if (c == '"') {
         int e = stringEnd(s, i);
         return e < 0 ? -1 : e + 1;
      }
      if (c == '{' || c == '[') {
         int depth = 0;
         for (int k = i; k < s.length(); k++) {
            char d = s.charAt(k);
            if (d == '"') {
               k = stringEnd(s, k);
               if (k < 0) {
                  return -1;
               }
            } else if (d == '{' || d == '[') {
               depth++;
            } else if (d == '}' || d == ']') {
               if (--depth == 0) {
                  return k + 1;
               }
            }
         }
         return -1;
      }
      int k = i;
      while (k < s.length() && ",}]\r\n".indexOf(s.charAt(k)) < 0) {
         k++;
      }
      while (k > i && Character.isWhitespace(s.charAt(k - 1))) {
         k--;
      }
      return k;
   }

   private static void parseLayout() {
      INTS.clear();
      DOUBLES.clear();
      String[] intKeys = new String[]{
         "fpsX",
         "fpsY",
         "armorX",
         "armorY",
         "keystrokesX",
         "keystrokesY",
         "compassX",
         "compassY",
         "coordsX",
         "coordsY",
         "pingX",
         "pingY",
         "potionsX",
         "potionsY",
         "directionX",
         "directionY",
         "clockX",
         "clockY",
         "sessionX",
         "sessionY",
         "memoryX",
         "memoryY"
      };

      for (String key : intKeys) {
         INTS.put(key, (int)Math.round(matchNumber("\"" + key + "\"\\s*:\\s*(-?\\d+(?:\\.\\d+)?)", -1.0)));
      }

      parseTipPos("coords");
      parseTipPos("ping");
      parseTipPos("potions");
      parseTipPos("direction");
      parseTipPos("clock");
      parseTipPos("session");
      parseTipPos("memory");
      parseTipPos("reach");
      parseTipPos("combo");
      parseTipPos("speed");
      parseTipPos("server");
      parseTipPos("day");
      for (String extra : new String[]{"biome", "cps", "pot_counter", "inventory", "items", "cooldowns", "target", "totem_pops", "pearl_timer", "pack", "food"}) {
         parseTipPos(extra);
      }
      INTS.put("motionBlurStrength", (int)Math.round(matchNumber("\"motionBlurStrength\"\\s*:\\s*(-?\\d+(?:\\.\\d+)?)", 5.0)));
      INTS.put("slowSwingSpeed", (int)Math.round(matchNumber("\"slowSwingSpeed\"\\s*:\\s*(-?\\d+(?:\\.\\d+)?)", 10.0)));
      INTS.put("fullbrightStrength", (int)Math.round(matchNumber("\"fullbrightStrength\"\\s*:\\s*(-?\\d+(?:\\.\\d+)?)", 10.0)));
      INTS.put("saturationLevel", (int)Math.round(matchNumber("\"saturationLevel\"\\s*:\\s*(-?\\d+(?:\\.\\d+)?)", 13.0)));
      INTS.put("crystalVolume", (int)Math.round(matchNumber("\"crystalVolume\"\\s*:\\s*(-?\\d+(?:\\.\\d+)?)", 80.0)));
      INTS.put("crystalPitch", (int)Math.round(matchNumber("\"crystalPitch\"\\s*:\\s*(-?\\d+(?:\\.\\d+)?)", 100.0)));
      INTS.put("crystalSpin", (int)Math.round(matchNumber("\"crystalSpin\"\\s*:\\s*(-?\\d+(?:\\.\\d+)?)", 100.0)));
      DOUBLES.put("hudScale", matchNumber("\"hudScale\"\\s*:\\s*(-?\\d+(?:\\.\\d+)?)", 1.0));
      DOUBLES.put("menuScale", matchNumber("\"menuScale\"\\s*:\\s*(-?\\d+(?:\\.\\d+)?)", 1.0));
      DOUBLES.put("menuOpacity", matchNumber("\"menuOpacity\"\\s*:\\s*(-?\\d+(?:\\.\\d+)?)", 1.0));
      DOUBLES.put("iconOpacity", matchNumber("\"iconOpacity\"\\s*:\\s*(-?\\d+(?:\\.\\d+)?)", 1.0));
      if (cachedRaw.contains("\"hudBgOpacity\"")) {
         DOUBLES.put("hudBgOpacity", matchNumber("\"hudBgOpacity\"\\s*:\\s*(-?\\d+(?:\\.\\d+)?)", 0.72));
      }

      String[] modules = new String[]{"fps", "armor", "keystrokes", "compass", "coords", "ping", "potions", "direction", "clock", "session", "memory", "reach", "combo", "speed", "server", "day", "biome", "cps", "pot_counter", "inventory", "items", "cooldowns", "target", "totem_pops", "pearl_timer", "pack", "food"};

      for (String id : modules) {
         String scaleKey = id + "Scale";
         String opKey = id + "Opacity";
         if (cachedRaw.contains("\"" + scaleKey + "\"")) {
            DOUBLES.put(scaleKey, matchNumber("\"" + scaleKey + "\"\\s*:\\s*(-?\\d+(?:\\.\\d+)?)", 1.0));
         } else {
            DOUBLES.put(scaleKey, 1.0);
         }

         if (cachedRaw.contains("\"" + opKey + "\"")) {
            DOUBLES.put(opKey, matchNumber("\"" + opKey + "\"\\s*:\\s*(-?\\d+(?:\\.\\d+)?)", defaultOpacity(id)));
         }
      }
   }

   private static double defaultOpacity(String id) {
      return switch (id) {
         case "armor" -> 0.35;
         case "keystrokes" -> 0.62;
         case "fps" -> 0.9;
         case "compass" -> 0.45;
         default -> 0.72;
      };
   }

   private static void parseTipPos(String id) {
      Pattern p = Pattern.compile("\"" + id + "\"\\s*:\\s*\\{[^}]*?\"x\"\\s*:\\s*(-?\\d+(?:\\.\\d+)?)[^}]*?\"y\"\\s*:\\s*(-?\\d+(?:\\.\\d+)?)", 34);
      Matcher m = p.matcher(cachedRaw);
      if (m.find()) {
         try {
            INTS.put(id + "X", (int)Math.round(Double.parseDouble(m.group(1))));
            INTS.put(id + "Y", (int)Math.round(Double.parseDouble(m.group(2))));
         } catch (NumberFormatException var4) {
         }
      }
   }

   private static void parseCrosshair() {
      Matcher prefsBlock = Pattern.compile("\"crosshairPrefs\"\\s*:\\s*\\{([^}]*)\\}", 32).matcher(cachedRaw);
      String block = prefsBlock.find() ? prefsBlock.group(1) : "";
      if (block.isBlank()) {
         crosshairStyle = "cross";
         crosshairColor = "accent";
         crosshairSize = 16;
         crosshairGap = 4;
         crosshairThickness = 2;
         crosshairOutline = true;
         crosshairDot = false;
         crosshairShowInF5 = true;
         crosshairDynamic = true;
      } else {
         Matcher styleM = Pattern.compile("\"style\"\\s*:\\s*\"([^\"]+)\"").matcher(block);
         crosshairStyle = (styleM.find() ? styleM.group(1) : "cross").toLowerCase(Locale.ROOT);
         if (!crosshairStyle.equals("dot")
            && !crosshairStyle.equals("circle")
            && !crosshairStyle.equals("crossdot")
            && !crosshairStyle.equals("box")
            && !crosshairStyle.equals("arrow")
            && !crosshairStyle.equals("tshape")
            && !crosshairStyle.equals("xcross")) {
            crosshairStyle = "cross";
         }

         Matcher colorM = Pattern.compile("\"color\"\\s*:\\s*\"([^\"]+)\"").matcher(block);
         crosshairColor = colorM.find() ? colorM.group(1) : "accent";
         crosshairSize = clamp((int)Math.round(matchNumberIn("\"size\"\\s*:\\s*(-?\\d+(?:\\.\\d+)?)", block, 16.0)), 0, 48);
         crosshairGap = clamp((int)Math.round(matchNumberIn("\"gap\"\\s*:\\s*(-?\\d+(?:\\.\\d+)?)", block, 4.0)), 0, 24);
         crosshairThickness = clamp((int)Math.round(matchNumberIn("\"thickness\"\\s*:\\s*(-?\\d+(?:\\.\\d+)?)", block, 2.0)), 0, 8);
         Matcher outM = Pattern.compile("\"outline\"\\s*:\\s*(true|false)", 2).matcher(block);
         crosshairOutline = !outM.find() || Boolean.parseBoolean(outM.group(1));
         Matcher dotM = Pattern.compile("\"dot\"\\s*:\\s*(true|false)", 2).matcher(block);
         crosshairDot = dotM.find() && Boolean.parseBoolean(dotM.group(1));
         Matcher f5M = Pattern.compile("\"showInF5\"\\s*:\\s*(true|false)", 2).matcher(block);
         crosshairShowInF5 = !f5M.find() || Boolean.parseBoolean(f5M.group(1));
         Matcher dynM = Pattern.compile("\"dynamic\"\\s*:\\s*(true|false)", 2).matcher(block);
         crosshairDynamic = !dynM.find() || Boolean.parseBoolean(dynM.group(1));
      }
   }

   private static void parseAccent(Path appearance) throws IOException {
      if (!Files.isRegularFile(appearance)) {
         accentArgb = -5745161;
         militaryTime = false;
      } else {
         String raw = Files.readString(appearance, StandardCharsets.UTF_8);
         Matcher m = Pattern.compile("\"accentColor\"\\s*:\\s*\"([^\"]+)\"").matcher(raw);
         if (m.find()) {
            accentArgb = resolveColor(m.group(1));
         } else {
            accentArgb = -5745161;
         }

         Matcher mil = Pattern.compile("\"militaryTime\"\\s*:\\s*(true|false)", 2).matcher(raw);
         militaryTime = mil.find() && Boolean.parseBoolean(mil.group(1));
      }
   }

   private static void parseSession(Path session) throws IOException {
      if (Files.isRegularFile(session)) {
         String raw = Files.readString(session, StandardCharsets.UTF_8);
         Matcher m = Pattern.compile("\"sessionStart\"\\s*:\\s*(\\d+)").matcher(raw);
         if (m.find()) {
            sessionStartMs = Long.parseLong(m.group(1));
            return;
         }
      }

      Matcher m = Pattern.compile("\"sessionStart\"\\s*:\\s*(\\d+)").matcher(cachedRaw);
      if (m.find()) {
         sessionStartMs = Long.parseLong(m.group(1));
      } else if (sessionStartMs <= 0L) {
         sessionStartMs = System.currentTimeMillis();
      }
   }

   private static boolean matchBool(String regex, boolean fallback) {
      Matcher m = Pattern.compile(regex, 2).matcher(cachedRaw);
      return !m.find() ? fallback : Boolean.parseBoolean(m.group(1));
   }

   private static String matchString(String regex, String fallback) {
      Matcher m = Pattern.compile(regex, 2).matcher(cachedRaw);
      return m.find() ? m.group(1) : fallback;
   }

   private static double matchNumber(String regex, double fallback) {
      return matchNumberIn(regex, cachedRaw, fallback);
   }

   private static double matchNumberIn(String regex, String raw, double fallback) {
      Matcher m = Pattern.compile(regex, 2).matcher(raw);
      if (!m.find()) {
         return fallback;
      }

      try {
         return Double.parseDouble(m.group(1));
      } catch (NumberFormatException e) {
         return fallback;
      }
   }

   private static int clamp(int v, int min, int max) {
      return Math.max(min, Math.min(max, v));
   }

   private static double clampD(double v, double min, double max) {
      return Math.max(min, Math.min(max, v));
   }

   private interface Mutator {
      String apply(String var1);
   }
}
