package com.xclienthud;

import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import org.joml.Matrix3x2fStack;

public final class FpsRenderer {
   private FpsRenderer() {
   }

   /** "367 FPS" on one line, or just "367" with the label option off. */
   private static String text(Minecraft mc) {
      return HudOptions.on("fps", "label") ? mc.getFps() + " FPS" : String.valueOf(mc.getFps());
   }

   public static HudBounds bounds(Font font, Minecraft mc, int guiW, int guiH) {
      float scale = HudPanel.FPS.scale();
      // Same compact box as the one-line text HUDs: 6px either side, 5px above and below.
      int w = Math.round((Math.max(20, font.width(text(mc))) + 12) * scale);
      int h = Math.round(19.0F * scale);
      int x = HudPanel.FPS.resolveX(guiW, w);
      int y = HudPanel.FPS.resolveY(guiH, h);
      return new HudBounds(x, y, w, h);
   }

   public static void draw(GuiGraphicsExtractor graphics, Font font, Minecraft mc) {
      if (ModMenuPrefs.on("fps")) {
         if (mc.debugEntries == null || !mc.debugEntries.isOverlayVisible()) {
            float scale = HudPanel.FPS.scale();
            float opacity = HudPanel.FPS.bgOpacity();
            HudBounds box = bounds(font, mc, graphics.guiWidth(), graphics.guiHeight());
            graphics.nextStratum();
            if (opacity > 0.01F) {
               int bg = HudChrome.withAlpha(526350, opacity);
               int border = HudChrome.applyAlpha(HudChrome.accentBorder(0.28F), opacity);
               HudChrome.panel(graphics, box.x(), box.y(), box.w(), box.h(), bg, border);
            }

            Matrix3x2fStack pose = graphics.pose();
            pose.pushMatrix();
            pose.translate(box.x(), box.y());
            pose.scale(scale, scale);
            HudChrome.hudText(graphics, font, text(mc), 6, 5, -1, true);
            pose.popMatrix();
         }
      }
   }
}
