package com.xclienthud;

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import com.google.gson.JsonObject;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.util.Locale;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.navigation.ScreenRectangle;
import net.minecraft.client.renderer.state.gui.ScreenArea;

/**
 * Minecraft's own HUD pieces (scoreboard, boss bars, hotbar...), moved and resized from the HUD editor.
 * Offsets are a share of the screen from where Minecraft puts the piece, so they carry over to other
 * window sizes. The mixins call begin/end around each vanilla draw; what is drawn in between is measured,
 * so the editor outlines the piece exactly as the server shows it.
 */
public final class VanillaHud {
   public enum Piece {
      SCOREBOARD("Scoreboard", "hide_scoreboard"),
      BOSS_BARS("Boss bars", "hide_boss_bars"),
      CHAT("Chat", null),
      TAB_LIST("Player list", null),
      TITLE("Titles", "hide_titles"),
      ACTION_BAR("Action bar", null),
      ITEM_NAME("Item name", null),
      EFFECTS("Effects", "potions"),
      HOTBAR("Hotbar", null),
      XP("XP bar", null),
      HEARTS("Hearts", "hide_health"),
      ARMOR("Armor bar", "hide_health"),
      HUNGER("Hunger", "hide_health"),
      AIR("Air bubbles", "hide_health"),
      MOUNT("Mount health", "hide_health"),
      SUBTITLES("Subtitles", null);

      public final String label;
      private final String hiddenBy;
      private double offX;
      private double offY;
      private double scale = 1.0;
      /** Keeps a moved piece on screen when it grows (a longer scoreboard, for example). */
      private double fixX;
      private double fixY;
      private int[] measuring;
      private int[] measured;

      Piece(String label, String hiddenBy) {
         this.label = label;
         this.hiddenBy = hiddenBy;
      }

      public boolean moved() {
         return this.offX != 0.0 || this.offY != 0.0 || this.scale != 1.0;
      }

      public boolean showing() {
         return this.measured != null;
      }

      public double scale() {
         return this.scale;
      }

      public boolean editable() {
         if (this.hiddenBy != null && ModMenuPrefs.on(this.hiddenBy)) {
            return false;
         }
         if (this == HUNGER && ModMenuPrefs.on("hide_hunger")) {
            return false;
         }
         // Shares the hunger bar's spot, so it only shows while riding.
         return this != MOUNT || this.measured != null;
      }

      /** Where the piece is now, or where it would be when nothing is showing. */
      public HudBounds bounds(int gw, int gh) {
         if (this.measured != null) {
            int[] m = this.measured;
            return new HudBounds(m[0], m[1], Math.max(4, m[2] - m[0]), Math.max(4, m[3] - m[1]));
         }
         int[] d = this.home(gw, gh);
         double ax = this.anchorX(gw, gh);
         double ay = this.anchorY(gw, gh);
         return new HudBounds(
            (int)Math.round((d[0] - ax) * this.scale + ax + this.offX * gw),
            (int)Math.round((d[1] - ay) * this.scale + ay + this.offY * gh),
            Math.max(4, (int)Math.round(d[2] * this.scale)),
            Math.max(4, (int)Math.round(d[3] * this.scale))
         );
      }

      public double shiftX(int gw) {
         return this.offX * gw + this.fixX;
      }

      public double shiftY(int gh) {
         return this.offY * gh + this.fixY;
      }

      public void setShift(double x, double y, int gw, int gh) {
         this.offX = x / Math.max(1, gw);
         this.offY = y / Math.max(1, gh);
         this.fixX = 0.0;
         this.fixY = 0.0;
      }

      public void setScale(double s) {
         this.scale = Math.max(0.5, Math.min(2.0, Math.round(s * 20.0) / 20.0));
      }

      public void reset() {
         this.offX = 0.0;
         this.offY = 0.0;
         this.fixX = 0.0;
         this.fixY = 0.0;
         this.scale = 1.0;
      }

      private double anchorX(int gw, int gh) {
         int[] d = this.home(gw, gh);
         return d[0] + d[2] / 2.0;
      }

      private double anchorY(int gw, int gh) {
         int[] d = this.home(gw, gh);
         return d[1] + d[3] / 2.0;
      }

      /** Minecraft's usual x, y, width, height for this piece. */
      private int[] home(int gw, int gh) {
         int cx = gw / 2;
         return switch (this) {
            case SCOREBOARD -> new int[]{gw - 101, gh / 2 - 60, 98, 100};
            case BOSS_BARS -> new int[]{cx - 91, 3, 182, 14};
            case CHAT -> new int[]{0, gh - 130, Math.min(320, gw), 90};
            case TAB_LIST -> new int[]{cx - 100, 10, 200, 40};
            case TITLE -> new int[]{cx - 100, gh / 2 - 40, 200, 66};
            case ACTION_BAR -> new int[]{cx - 60, gh - 72, 120, 9};
            case ITEM_NAME -> new int[]{cx - 50, gh - 59, 100, 9};
            case EFFECTS -> new int[]{gw - 51, 1, 50, 24};
            case HOTBAR -> new int[]{cx - 91, gh - 22, 182, 22};
            case XP -> new int[]{cx - 91, gh - 29, 182, 5};
            case HEARTS -> new int[]{cx - 91, gh - 39, 81, 9};
            case ARMOR -> new int[]{cx - 91, gh - 49, 81, 9};
            case HUNGER, MOUNT -> new int[]{cx + 10, gh - 39, 81, 9};
            case AIR -> new int[]{cx + 10, gh - 49, 81, 9};
            case SUBTITLES -> new int[]{gw - 102, gh - 48, 100, 11};
         };
      }
   }

   private static final Gson GSON = new GsonBuilder().setPrettyPrinting().create();
   private static Piece current;
   private static boolean loaded;

   private VanillaHud() {
   }

   private static Path file() {
      return ModMenuPrefs.xclientDir().resolve("vanilla-hud.json");
   }

   private static void load() {
      if (loaded) {
         return;
      }
      loaded = true;
      try {
         if (!Files.isRegularFile(file())) {
            return;
         }
         JsonObject all = GSON.fromJson(Files.readString(file(), StandardCharsets.UTF_8), JsonObject.class);
         if (all == null) {
            return;
         }
         for (Piece p : Piece.values()) {
            JsonObject o = all.getAsJsonObject(p.name().toLowerCase(Locale.ROOT));
            if (o != null) {
               p.offX = Math.max(-1.0, Math.min(1.0, o.get("x").getAsDouble()));
               p.offY = Math.max(-1.0, Math.min(1.0, o.get("y").getAsDouble()));
               p.setScale(o.get("scale").getAsDouble());
            }
         }
      } catch (Exception e) {
         System.err.println("[X Client] Could not read vanilla-hud.json: " + e);
      }
   }

   public static void save() {
      try {
         JsonObject all = new JsonObject();
         for (Piece p : Piece.values()) {
            if (p.moved()) {
               JsonObject o = new JsonObject();
               o.addProperty("x", p.offX);
               o.addProperty("y", p.offY);
               o.addProperty("scale", p.scale);
               all.add(p.name().toLowerCase(Locale.ROOT), o);
            }
         }
         Path tmp = file().resolveSibling("vanilla-hud.json.tmp");
         Files.writeString(tmp, GSON.toJson(all), StandardCharsets.UTF_8);
         Files.move(tmp, file(), StandardCopyOption.REPLACE_EXISTING);
      } catch (Exception e) {
         System.err.println("[X Client] Could not save vanilla-hud.json: " + e);
      }
   }

   /** Start of a HUD frame: last frame's measurements become the current ones. */
   public static void frame(int gw, int gh) {
      load();
      current = null;
      for (Piece p : Piece.values()) {
         p.measured = p.measuring;
         p.measuring = null;
         if (p.measured != null && p.moved()) {
            p.fixX = fix(p.measured[0] - p.fixX, p.measured[2] - p.fixX, gw);
            p.fixY = fix(p.measured[1] - p.fixY, p.measured[3] - p.fixY, gh);
         }
      }
   }

   private static double fix(double lo, double hi, int size) {
      if (hi - lo > size) {
         return 0.0;
      }
      return lo < 0.0 ? -lo : (hi > size ? size - hi : 0.0);
   }

   public static void begin(GuiGraphicsExtractor g, Piece p) {
      load();
      g.pose().pushMatrix();
      if (p.moved()) {
         int gw = g.guiWidth();
         int gh = g.guiHeight();
         float ax = (float)p.anchorX(gw, gh);
         float ay = (float)p.anchorY(gw, gh);
         g.pose().translate((float)Math.round(p.shiftX(gw)), (float)Math.round(p.shiftY(gh)));
         if (p.scale != 1.0) {
            g.pose().translate(ax, ay);
            g.pose().scale((float)p.scale, (float)p.scale);
            g.pose().translate(-ax, -ay);
         }
      }
      current = p.moved() || Minecraft.getInstance().gui.screen() instanceof HudEditScreen ? p : null;
   }

   public static void end(GuiGraphicsExtractor g) {
      g.pose().popMatrix();
      current = null;
   }

   /** Called for everything added to the GUI; only measures inside begin/end. */
   public static void measure(ScreenArea area) {
      Piece p = current;
      if (p == null) {
         return;
      }
      ScreenRectangle r = area.bounds();
      if (r == null || r.width() <= 0 || r.height() <= 0) {
         return;
      }
      if (p.measuring == null) {
         p.measuring = new int[]{r.left(), r.top(), r.right(), r.bottom()};
      } else {
         p.measuring[0] = Math.min(p.measuring[0], r.left());
         p.measuring[1] = Math.min(p.measuring[1], r.top());
         p.measuring[2] = Math.max(p.measuring[2], r.right());
         p.measuring[3] = Math.max(p.measuring[3], r.bottom());
      }
   }

   /** Screen position to where vanilla thinks the chat is, so links in a moved chat still click. */
   public static int chatMouseX(int x) {
      int gw = Minecraft.getInstance().getWindow().getGuiScaledWidth();
      int gh = Minecraft.getInstance().getWindow().getGuiScaledHeight();
      Piece p = Piece.CHAT;
      double a = p.anchorX(gw, gh);
      return p.moved() ? (int)Math.floor((x + 0.5 - Math.round(p.shiftX(gw)) - a) / p.scale + a) : x;
   }

   public static int chatMouseY(int y) {
      int gw = Minecraft.getInstance().getWindow().getGuiScaledWidth();
      int gh = Minecraft.getInstance().getWindow().getGuiScaledHeight();
      Piece p = Piece.CHAT;
      double a = p.anchorY(gw, gh);
      return p.moved() ? (int)Math.floor((y + 0.5 - Math.round(p.shiftY(gh)) - a) / p.scale + a) : y;
   }
}
