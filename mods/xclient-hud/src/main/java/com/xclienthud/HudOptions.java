package com.xclienthud;

import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * Display options for each HUD, shown on its settings page (gear on the HUD's tile). Stored in
 * mod-menu.json as "<hud>_<option>": true/false. Renderers ask {@link #on(String, String)}.
 */
public final class HudOptions {
   public record Option(String key, String label, String desc, boolean def) {
   }

   private static final Map<String, List<Option>> OPTIONS = new LinkedHashMap<>();

   /** A color swatch row (values are "#rrggbb" or "accent") or a pick-one row, stored as "<hud>_<key>": "value". */
   public record Style(String key, String label, String desc, boolean isColor, List<String> values, List<String> labels, String def) {
      static Style choice(String key, String label, String desc, List<String> values, List<String> labels, String def) {
         return new Style(key, label, desc, false, values, labels, def);
      }

      static Style color(String key, String label, String desc, String def) {
         return new Style(key, label, desc, true, SWATCHES, List.of(), def);
      }
   }

   /** Lunar-style palette: white, the Minecraft name colors, then the client accent. */
   public static final List<String> SWATCHES = List.of(
      "#ffffff", "#ff5555", "#ffaa00", "#ffff55", "#55ff55", "#55ffff", "#5599ff", "#c77dff", "#ff77cc", "accent"
   );
   private static final Map<String, List<Style>> STYLES = new LinkedHashMap<>();
   /** HUDs drawn by TipsRenderer.drawTip (title + value boxes). */
   private static final List<String> TIP_HUDS = List.of(
      "coords", "ping", "clock", "session", "direction", "memory", "reach", "combo", "speed", "server", "day", "biome", "cps", "pot_counter", "pearl_timer", "pack"
   );

   static {
      OPTIONS.put("armor", List.of(
         new Option("number", "Durability number", "How many uses each piece has left", true),
         new Option("pct", "Durability %", "Percent of durability left", true),
         new Option("ench", "Enchantments", "Protection level, plus Unbreaking and Mending", true),
         new Option("bar", "Durability bar", "Colored bar under each piece", true),
         new Option("held", "Held item", "Also show the tool or weapon in your hand", true)
      ));
      OPTIONS.put("fps", List.of(new Option("label", "FPS label", "\"FPS\" after the number", true)));
      OPTIONS.put("keystrokes", List.of(new Option("cps", "Show CPS", "Clicks per second on the mouse buttons", true)));
      OPTIONS.put("coords", List.of(
         new Option("decimals", "Decimals", "Exact position, e.g. 120.4 64.0 -33.7", false),
         new Option("nether", "Other dimension", "Matching Nether / Overworld coordinates", false)
      ));
      OPTIONS.put("ping", List.of(new Option("color", "Color by quality", "Green under 80 ms, yellow under 150, red above", true)));
      OPTIONS.put("clock", List.of(
         new Option("seconds", "Seconds", "Show seconds on the clock", true),
         new Option("h24", "24-hour time", "13:00 instead of 1:00 PM", false)
      ));
      OPTIONS.put("server", List.of(new Option("logo", "Server logo", "The server's icon from the server list", true)));
      OPTIONS.put("direction", List.of(new Option("yaw", "Yaw degrees", "The exact angle you're facing", true)));
      OPTIONS.put("memory", List.of(new Option("pct", "Percent", "Show memory used as a percent", false)));
      OPTIONS.put("items", List.of(
         new Option("low", "Low warning", "Turn a count red when you're running low", true),
         new Option("zero", "Show empty", "Keep totems, gapples and pearls shown at 0", false)
      ));
      OPTIONS.put("cooldowns", List.of(new Option("bar", "Progress bar", "Bar that fills as the cooldown ends", true)));
      OPTIONS.put("target", List.of(
         new Option("distance", "Distance", "How far away your target is", true),
         new Option("armor", "Armor", "Your target's armor points", true)
      ));
      OPTIONS.put("totem_pops", List.of(
         new Option("self", "Your own pops", "Also count totems you pop", true),
         new Option("alert", "Pop alert", "Flash a short message when someone pops", false)
      ));
      STYLES.put("totem_pops", List.of(
         Style.choice("self_name", "Your name", "What your own row says", List.of("you", "username"), List.of("You", "Username"), "you"),
         Style.color("self_color", "Your name color", "Color of your own name", "#ffffff"),
         Style.choice("opp_name", "Opponent name", "Their username, or just \"Opponent\"", List.of("username", "opponent"), List.of("Username", "Opponent"), "username"),
         Style.color("opp_color", "Opponent name color", "Color of everyone else's name", "#ffffff"),
         Style.choice("count_color", "Count color", "How the pop count is colored", List.of("traffic", "accent", "white"), List.of("Traffic", "Accent", "White"), "traffic")
      ));
      // Lunar-style look for every text HUD (TipsRenderer). Defaults match the original stacked look.
      List<Style> tip = List.of(
         Style.choice("layout", "Layout", "\"367 FPS\" style, label above, or on one line", List.of("suffix", "stacked", "inline", "brackets"), List.of("Value first", "Stacked", "Inline", "[ ]"), "suffix"),
         Style.color("text_color", "Text color", "Color of the value", "#ffffff"),
         Style.color("title_color", "Label color", "Color of the HUD's name", "#ffffff"),
         Style.choice("shadow", "Text shadow", "Drop shadow behind the text", List.of("off", "on"), List.of("Off", "On"), "on")
      );
      for (String id : TIP_HUDS) {
         STYLES.put(id, tip);
      }
      OPTIONS.put("food", List.of(
         new Option("saturation", "Saturation outline", "Gold outline on your hunger bar for the saturation you have", true),
         new Option("held", "Held food preview", "Flashes the hunger and saturation the food in your hand restores", true)
      ));
   }

   private HudOptions() {
   }

   /** Text HUDs with a small title line ("PEARL", "PING"...) that the player can hide. */
   private static final java.util.Set<String> TITLED = java.util.Set.of(
      "coords", "ping", "clock", "session", "memory", "reach", "combo", "speed", "server", "day", "biome", "cps", "pot_counter",
      "pearl_timer", "pack", "totem_pops"
   );
   private static final Option TITLE = new Option("title", "Show title", "The HUD's name above its value; off shows just the value", true);
   private static final Map<String, List<Option>> WITH_TITLE = new java.util.concurrent.ConcurrentHashMap<>();

   public static List<Option> of(String hud) {
      List<Option> base = OPTIONS.getOrDefault(hud, List.of());
      if (hud == null || !TITLED.contains(hud)) {
         return base;
      }

      return WITH_TITLE.computeIfAbsent(hud, h -> {
         List<Option> all = new java.util.ArrayList<>();
         all.add(TITLE);
         all.addAll(base);
         return List.copyOf(all);
      });
   }

   /** Whether this HUD draws its title line. */
   public static boolean showTitle(String hud) {
      return on(hud, "title");
   }

   public static boolean on(String hud, String option) {
      for (Option o : of(hud)) {
         if (o.key.equals(option)) {
            return ModMenuPrefs.opt(hud + "_" + option, o.def);
         }
      }

      return true;
   }

   public static void set(String hud, String option, boolean value) {
      ModMenuPrefs.setOpt(hud + "_" + option, value);
   }

   public static List<Style> styles(String hud) {
      return STYLES.getOrDefault(hud, List.of());
   }

   public static String style(String hud, String key) {
      for (Style s : styles(hud)) {
         if (s.key.equals(key)) {
            String v = ModMenuPrefs.strPref(hud + "_" + key, s.def);
            return s.values.contains(v) ? v : s.def;
         }
      }

      return "";
   }

   public static void setStyle(String hud, String key, String value) {
      ModMenuPrefs.setStrPref(hud + "_" + key, value);
   }

   /** ARGB for a stored swatch value ("#rrggbb" or "accent"). */
   public static int argb(String value) {
      if ("accent".equals(value)) {
         return HudChrome.accentBright(1.0F);
      }

      try {
         return 0xFF000000 | Integer.parseInt(value.substring(1), 16);
      } catch (Exception e) {
         return 0xFFFFFFFF;
      }
   }

   public static int colorOf(String hud, String key) {
      return argb(style(hud, key));
   }
}
