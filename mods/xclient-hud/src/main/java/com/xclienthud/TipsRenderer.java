package com.xclienthud;

import java.time.LocalTime;
import java.time.format.DateTimeFormatter;
import java.util.Locale;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.core.BlockPos;
import net.minecraft.core.Direction;
import org.joml.Matrix3x2fStack;

public final class TipsRenderer {
   private static final DateTimeFormatter CLOCK_12 = DateTimeFormatter.ofPattern("h:mm:ss a");
   private static final DateTimeFormatter CLOCK_24 = DateTimeFormatter.ofPattern("HH:mm:ss");
   private static final int TITLE_GAP = 2;

   private TipsRenderer() {
   }

   public static void draw(GuiGraphicsExtractor graphics, Font font, Minecraft mc) {
      LocalPlayer player = mc.player;
      if (player != null) {
         graphics.nextStratum();
         if (ModMenuPrefs.on("coords")) {
            drawTip(graphics, font, HudPanel.COORDS, "Coords", coordsText(mc, player), false);
         }

         if (ModMenuPrefs.on("ping")) {
            Integer ms = PingTracker.pingMs(mc);
            int color = ms == null || !HudOptions.on("ping", "color") ? -1 : ms < 80 ? 0xFF5CE07A : ms < 150 ? 0xFFFFD45A : 0xFFFF5A5A;
            drawTip(graphics, font, HudPanel.PING, "Ping", PingTracker.format(mc), true, color);
         }

         if (ModMenuPrefs.on("clock")) {
            drawTip(graphics, font, HudPanel.CLOCK, "Clock", LocalTime.now().format(clockFormat()), true);
         }

         if (ModMenuPrefs.on("session")) {
            drawTip(graphics, font, HudPanel.SESSION, "Session", formatSession(System.currentTimeMillis() - ModMenuPrefs.sessionStartMs()), true);
         }

         if (ModMenuPrefs.on("direction")) {
            float yaw = player.getYRot();
            Direction dir = Direction.fromYRot(yaw);
            drawTip(
               graphics, font, HudPanel.DIRECTION, "Direction", HudOptions.on("direction", "yaw") ? dir.getSerializedName() + " · " + String.format(Locale.ROOT, "%.0f°", normalizeYaw(yaw)) : dir.getSerializedName(), false
            );
         }

         if (ModMenuPrefs.on("memory")) {
            Runtime rt = Runtime.getRuntime();
            long used = Math.max(0L, (rt.totalMemory() - rt.freeMemory()) / 1048576L);
            long max = Math.max(1L, rt.maxMemory() / 1048576L);
            drawTip(graphics, font, HudPanel.MEMORY, "Memory", HudOptions.on("memory", "pct") ? Math.round(used * 100.0 / max) + "%" : used + " / " + max + " MB", true);
         }

         if (ModMenuPrefs.on("reach")) {
            drawTip(graphics, font, HudPanel.REACH, "Reach", InfoTracker.reachText(), true);
         }

         if (ModMenuPrefs.on("combo")) {
            drawTip(graphics, font, HudPanel.COMBO, "Combo", InfoTracker.comboText(), true);
         }

         if (ModMenuPrefs.on("speed")) {
            drawTip(graphics, font, HudPanel.SPEED, "Speed", InfoTracker.speedText(), true);
         }

         if (ModMenuPrefs.on("server")) {
            drawTip(graphics, font, HudPanel.SERVER, "Server", InfoTracker.serverText(mc), false, -1, serverLogo(mc));
         }

         if (ModMenuPrefs.on("cps")) {
            drawTip(graphics, font, HudPanel.CPS, "CPS", KeystrokesTracker.leftCps() + " | " + KeystrokesTracker.rightCps(), true);
         }

         if (ModMenuPrefs.on("pot_counter")) {
            drawTip(graphics, font, HudPanel.POT_COUNTER, "Pots", String.valueOf(ExtraHud.healthPots(player)), true);
         }

         if (ModMenuPrefs.on("biome")) {
            drawTip(graphics, font, HudPanel.BIOME, "Biome", biomeText(mc, player), false);
         }

         if (ModMenuPrefs.on("day")) {
            drawTip(graphics, font, HudPanel.DAY, "Day", InfoTracker.dayText(mc), true);
         }
      }
   }

   /** Width taken by an icon on the left of a tip (the server logo). */
   private static final int ICON_PAD = 26;
   private static final int ICON = 20;

   /** The server's icon for the Server Address HUD, when its Logo option is on. */
   public static net.minecraft.resources.Identifier serverLogo(Minecraft mc) {
      return HudOptions.on("server", "logo") ? ServerIcon.current(mc) : null;
   }

   public static HudBounds bounds(Font font, HudPanel panel, String title, String body, boolean largeBody, int guiW, int guiH) {
      return bounds(font, panel, title, body, largeBody, guiW, guiH, null);
   }

   public static HudBounds bounds(Font font, HudPanel panel, String title, String body, boolean largeBody, int guiW, int guiH,
      net.minecraft.resources.Identifier icon) {
      float scale = panel.scale();
      boolean titled = HudOptions.showTitle(panel.id);
      if (oneLine(panel.id)) {
         int lineW = font.width(linePrefix(panel.id, title, titled)) + font.width(body) + font.width(lineSuffix(panel.id, title, titled));
         int innerW = Math.max(20, lineW) + (icon != null ? ICON_PAD : 0);
         // Compact like Lunar: 6px either side, 5px above and below.
         int w = Math.round((innerW + 12) * scale);
         int h = Math.round((Math.max(9, icon != null ? ICON : 0) + 10) * scale);
         return new HudBounds(panel.resolveX(guiW, w), panel.resolveY(guiH, h), w, h);
      }

      int titleW = titled ? font.width(title.toUpperCase(Locale.ROOT)) : 0;
      float bodyScale = largeBody ? 1.15F : 1.0F;
      int bodyW = Math.round(font.width(body) * bodyScale);
      // Without the title the box hugs the value instead of keeping the 72px title width.
      int innerW = Math.max(titled ? 72 : 20, Math.max(titleW, bodyW)) + (icon != null ? ICON_PAD : 0);
      int w = Math.round((innerW + 20) * scale);
      int textH = (titled ? 9 + 2 : 0) + Math.round(9.0F * bodyScale);
      int h = Math.round((Math.max(textH, icon != null ? ICON : 0) + 16) * scale);
      int x = panel.resolveX(guiW, w);
      int y = panel.resolveY(guiH, h);
      return new HudBounds(x, y, w, h);
   }

   private static final DateTimeFormatter CLOCK_12_SHORT = DateTimeFormatter.ofPattern("h:mm a");
   private static final DateTimeFormatter CLOCK_24_SHORT = DateTimeFormatter.ofPattern("HH:mm");

   private static DateTimeFormatter clockFormat() {
      boolean h24 = ModMenuPrefs.militaryTime() || HudOptions.on("clock", "h24");
      boolean sec = HudOptions.on("clock", "seconds");
      return h24 ? (sec ? CLOCK_24 : CLOCK_24_SHORT) : (sec ? CLOCK_12 : CLOCK_12_SHORT);
   }

   private static String coordsText(Minecraft mc, LocalPlayer player) {
      String main = HudOptions.on("coords", "decimals")
         ? String.format(Locale.ROOT, "%.1f %.1f %.1f", player.getX(), player.getY(), player.getZ())
         : String.format(Locale.ROOT, "%d %d %d", player.blockPosition().getX(), player.blockPosition().getY(), player.blockPosition().getZ());
      if (HudOptions.on("coords", "nether") && mc.level != null) {
         String dim = mc.level.dimension().identifier().getPath();
         if (dim.equals("the_nether")) {
            main += String.format(Locale.ROOT, "  (OW %d %d)", (int)Math.floor(player.getX() * 8.0), (int)Math.floor(player.getZ() * 8.0));
         } else if (dim.equals("overworld")) {
            main += String.format(Locale.ROOT, "  (N %d %d)", (int)Math.floor(player.getX() / 8.0), (int)Math.floor(player.getZ() / 8.0));
         }
      }

      return main;
   }

   public static void drawTip(GuiGraphicsExtractor g, Font font, HudPanel panel, String title, String body, boolean largeBody) {
      drawTip(g, font, panel, title, body, largeBody, -1);
   }

   public static void drawTip(GuiGraphicsExtractor g, Font font, HudPanel panel, String title, String body, boolean largeBody, int bodyColor) {
      drawTip(g, font, panel, title, body, largeBody, bodyColor, null);
   }

   public static void drawTip(GuiGraphicsExtractor g, Font font, HudPanel panel, String title, String body, boolean largeBody, int bodyColor,
      net.minecraft.resources.Identifier icon) {
      float scale = panel.scale();
      float opacity = panel.bgOpacity();
      HudBounds box = bounds(font, panel, title, body, largeBody, g.guiWidth(), g.guiHeight(), icon);
      int bg = HudChrome.withAlpha(526350, opacity);
      int border = HudChrome.applyAlpha(HudChrome.accentBorder(0.28F), Math.max(0.15F, opacity));
      if (opacity > 0.01F) {
         HudChrome.panel(g, box.x(), box.y(), box.w(), box.h(), bg, border);
      }

      Matrix3x2fStack pose = g.pose();
      pose.pushMatrix();
      pose.translate(box.x(), box.y());
      pose.scale(scale, scale);
      int tx = 10;
      int ty = 8;
      if (icon != null && !oneLine(panel.id)) {
         // Server icons are 64x64; draw them as a crisp square to the left of the text.
         g.blit(net.minecraft.client.renderer.RenderPipelines.GUI_TEXTURED, icon, tx, ty, 0.0F, 0.0F, ICON, ICON, 64, 64, 64, 64);
         tx += ICON_PAD;
      }

      boolean shadow = "on".equals(HudOptions.style(panel.id, "shadow"));
      int valueColor = bodyColor != -1 ? bodyColor : HudOptions.colorOf(panel.id, "text_color");
      boolean titled = HudOptions.showTitle(panel.id);
      if (oneLine(panel.id)) {
         tx = 6 + (icon != null ? ICON_PAD : 0);
         ty = 5;
         // Lunar style: "Clock: 4:58 PM" or "[Clock: 4:58 PM]" on one line.
         int ly = icon != null ? ty + (ICON - 9) / 2 : ty;
         if (icon != null) {
            g.blit(net.minecraft.client.renderer.RenderPipelines.GUI_TEXTURED, icon, 6, ty, 0.0F, 0.0F, ICON, ICON, 64, 64, 64, 64);
         }
         String prefix = linePrefix(panel.id, title, titled);
         HudChrome.hudText(g, font, prefix, tx, ly, titleColor(panel.id), shadow);
         tx += font.width(prefix);
         HudChrome.hudText(g, font, body, tx, ly, valueColor, shadow);
         tx += font.width(body);
         HudChrome.hudText(g, font, lineSuffix(panel.id, title, titled), tx, ly, titleColor(panel.id), shadow);
         pose.popMatrix();
         return;
      }

      int bodyY = ty;
      if (titled) {
         if ("accent".equals(HudOptions.style(panel.id, "title_color"))) {
            HudChrome.labelUpper(g, font, title, tx, ty);
         } else {
            HudChrome.hudText(g, font, title.toUpperCase(Locale.ROOT), tx, ty, titleColor(panel.id), shadow);
         }
         bodyY = ty + 9 + 2;
      } else if (icon != null) {
         // Center the lone value on the icon.
         bodyY = ty + (ICON - Math.round(9.0F * (largeBody ? 1.15F : 1.0F))) / 2;
      }
      if (largeBody) {
         pose.pushMatrix();
         pose.translate(tx, bodyY);
         pose.scale(1.15F, 1.15F);
         HudChrome.hudText(g, font, body, 0, 0, valueColor, shadow);
         pose.popMatrix();
      } else {
         HudChrome.hudText(g, font, body, tx, bodyY, valueColor, shadow);
      }

      pose.popMatrix();
   }

   private static boolean oneLine(String id) {
      String layout = HudOptions.style(id, "layout");
      return "inline".equals(layout) || "brackets".equals(layout) || "suffix".equals(layout);
   }

   private static String linePrefix(String id, String title, boolean titled) {
      if ("suffix".equals(HudOptions.style(id, "layout"))) {
         return "";
      }
      String open = "brackets".equals(HudOptions.style(id, "layout")) ? "[" : "";
      return open + (titled ? title + ": " : "");
   }

   /** "Value first" puts the name after the value: "367 FPS", "45 ms Ping". */
   private static String lineSuffix(String id, String title, boolean titled) {
      String layout = HudOptions.style(id, "layout");
      if ("suffix".equals(layout)) {
         return titled ? " " + title : "";
      }
      return "brackets".equals(layout) ? "]" : "";
   }

   private static int titleColor(String id) {
      String v = HudOptions.style(id, "title_color");
      return "accent".equals(v) ? HudChrome.accentBright(0.85F) : HudOptions.argb(v);
   }

   /** "dark_forest" -> "Dark Forest". */
   private static String biomeText(Minecraft mc, LocalPlayer player) {
      if (mc.level == null) {
         return "";
      }
      String id = mc.level.getBiome(player.blockPosition()).unwrapKey().map(k -> k.identifier().getPath()).orElse("unknown");
      StringBuilder out = new StringBuilder();
      for (String part : id.split("_")) {
         if (!part.isEmpty()) {
            if (out.length() > 0) {
               out.append(' ');
            }
            out.append(Character.toUpperCase(part.charAt(0))).append(part.substring(1));
         }
      }
      return out.toString();
   }

   private static float normalizeYaw(float yaw) {
      float y = yaw % 360.0F;
      if (y < 0.0F) {
         y += 360.0F;
      }

      return y;
   }

   private static String formatSession(long ms) {
      long s = Math.max(0L, ms / 1000L);
      long h = s / 3600L;
      long m = s % 3600L / 60L;
      long sec = s % 60L;
      if (h > 0L) {
         return h + "h " + m + "m";
      } else {
         return m > 0L ? m + "m " + sec + "s" : sec + "s";
      }
   }
}
