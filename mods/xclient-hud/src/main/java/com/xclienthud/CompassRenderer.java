package com.xclienthud;

import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.player.LocalPlayer;
import org.joml.Matrix3x2fStack;

public final class CompassRenderer {
   private static final int BASE_W = 220;
   private static final int BASE_H = 36;
   private static final float PIXELS_PER_DEG = 2.4F;
   private static final int VISIBLE_HALF_DEG = 55;

   private CompassRenderer() {
   }

   public static HudBounds bounds(int guiW, int guiH) {
      float scale = HudPanel.COMPASS.scale();
      int w = Math.round(220.0F * scale);
      int h = Math.round(36.0F * scale);
      int x = HudPanel.COMPASS.resolveX(guiW, w);
      int y = HudPanel.COMPASS.resolveY(guiH, h);
      return new HudBounds(x, y, w, h);
   }

   public static void draw(GuiGraphicsExtractor graphics, Font font, LocalPlayer player) {
      if (ModMenuPrefs.on("compass") && player != null) {
         float scale = HudPanel.COMPASS.scale();
         float opacity = HudPanel.COMPASS.bgOpacity();
         HudBounds box = bounds(graphics.guiWidth(), graphics.guiHeight());
         float heading = compassHeading(player.getYRot());
         graphics.nextStratum();
         int bg = HudChrome.withAlpha(526350, opacity);
         int border = HudChrome.applyAlpha(HudChrome.accentBorder(0.28F), Math.max(0.15F, opacity));
         if (opacity > 0.01F) {
            HudChrome.panel(graphics, box.x(), box.y(), box.w(), box.h(), bg, border);
         }

         Matrix3x2fStack pose = graphics.pose();
         pose.pushMatrix();
         pose.translate(box.x(), box.y());
         pose.scale(scale, scale);
         int cx = 110;
         int tickBaseY = 18;
         int labelY = 24;

         for (int deg = -55; deg <= 55; deg++) {
            float world = wrapDeg(heading + deg);
            float x = cx + deg * 2.4F;
            if (!(x < 4.0F) && !(x > 216.0F)) {
               float edge = edgeFade(Math.abs(deg) / 55.0F);
               int rounded = Math.round(world);
               boolean major = rounded % 15 == 0;
               boolean cardinal = isCardinalOrOrdinal(rounded);
               int tickH = cardinal ? 8 : (major ? 6 : 3);
               int tickColor = HudChrome.withAlpha(16777215, edge * (cardinal ? 1.0F : (major ? 0.85F : 0.45F)));
               int tx = Math.round(x);
               graphics.fill(tx, tickBaseY - tickH, tx + 1, tickBaseY, tickColor);
               if (major) {
                  String label = tickLabel(rounded);
                  int tw = font.width(label);
                  int alpha = Math.round(edge * 255.0F) & 0xFF;
                  HudChrome.hudText(graphics, font, label, tx - tw / 2, labelY, alpha << 24 | 16777215, false);
               }
            }
         }

         String degText = String.valueOf(Math.round(heading));
         int degW = font.width(degText);
         HudChrome.hudText(graphics, font, degText, cx - degW / 2, 2, -1, true);
         graphics.fill(cx - 3, 12, cx + 4, 13, -1);
         graphics.fill(cx - 2, 13, cx + 3, 14, -1);
         graphics.fill(cx - 1, 14, cx + 2, 15, -1);
         graphics.fill(cx, 15, cx + 1, 16, -1);
         pose.popMatrix();
         WaypointRenderer.drawCompassHints(graphics, font, Minecraft.getInstance(), box);
      }
   }

   public static float compassHeading(float mcYaw) {
      return wrapDeg(mcYaw + 180.0F);
   }

   private static float wrapDeg(float deg) {
      float d = deg % 360.0F;
      if (d < 0.0F) {
         d += 360.0F;
      }

      return d;
   }

   private static boolean isCardinalOrOrdinal(int deg) {
      int d = (deg % 360 + 360) % 360;
      return d == 0 || d == 45 || d == 90 || d == 135 || d == 180 || d == 225 || d == 270 || d == 315;
   }

   private static String tickLabel(int deg) {
      int d = (deg % 360 + 360) % 360;

      return switch (d) {
         case 0 -> "N";
         case 45 -> "NE";
         case 90 -> "E";
         case 135 -> "SE";
         case 180 -> "S";
         case 225 -> "SW";
         case 270 -> "W";
         case 315 -> "NW";
         default -> String.valueOf(d);
      };
   }

   private static float edgeFade(float t) {
      return t < 0.55F ? 1.0F : Math.max(0.0F, 1.0F - (t - 0.55F) / 0.45F);
   }
}
