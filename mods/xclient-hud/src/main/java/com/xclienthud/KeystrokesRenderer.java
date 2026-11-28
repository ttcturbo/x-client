package com.xclienthud;

import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import org.joml.Matrix3x2fStack;

public final class KeystrokesRenderer {
   private static final int KEY_SIZE = 28;
   private static final int GAP = 4;
   private static final int MOUSE_H = 16;
   /** Seconds for a key to fade fully in or out. */
   private static final float FADE = 0.08F;
   /** Press fade per key: W, A, S, D, LMB, RMB. */
   private static final float[] press = new float[6];
   private static long lastNanos;

   private KeystrokesRenderer() {
   }

   public static HudBounds bounds(int guiW, int guiH) {
      float scale = HudPanel.KEYSTROKES.scale();
      int innerW = 92;
      int innerH = 82;
      int w = Math.round((innerW + 16) * scale);
      int h = Math.round((innerH + 16) * scale);
      int x = HudPanel.KEYSTROKES.resolveX(guiW, w);
      int y = HudPanel.KEYSTROKES.resolveY(guiH, h);
      return new HudBounds(x, y, w, h);
   }

   public static void draw(GuiGraphicsExtractor graphics, Font font, Minecraft mc) {
      if (ModMenuPrefs.on("keystrokes")) {
         KeystrokesTracker.tick(mc);
         animate(new boolean[]{
            KeystrokesTracker.w(mc), KeystrokesTracker.a(mc), KeystrokesTracker.s(mc), KeystrokesTracker.d(mc),
            KeystrokesTracker.lmb(mc), KeystrokesTracker.rmb(mc)
         });
         float scale = HudPanel.KEYSTROKES.scale();
         float opacity = HudPanel.KEYSTROKES.bgOpacity();
         HudBounds box = bounds(graphics.guiWidth(), graphics.guiHeight());
         graphics.nextStratum();
         int bg = HudChrome.withAlpha(526350, opacity);
         int border = HudChrome.applyAlpha(HudChrome.accentBorder(0.3F), Math.max(0.15F, opacity));
         if (opacity > 0.01F) {
            HudChrome.hudBox(graphics, box.x(), box.y(), box.w(), box.h(), 6.0F * scale, bg);
         }

         Matrix3x2fStack pose = graphics.pose();
         pose.pushMatrix();
         pose.translate(box.x(), box.y());
         pose.scale(scale, scale);
         pose.translate(8.0F, 8.0F);
         int row2Y = KEY_SIZE + GAP;
         int mouseY = row2Y + KEY_SIZE + 6;
         int gridW = KEY_SIZE * 3 + GAP * 2;
         HudChrome.keyCap(graphics, font, "W", KEY_SIZE + GAP, 0, KEY_SIZE, KEY_SIZE, press[0]);
         HudChrome.keyCap(graphics, font, "A", 0, row2Y, KEY_SIZE, KEY_SIZE, press[1]);
         HudChrome.keyCap(graphics, font, "S", KEY_SIZE + GAP, row2Y, KEY_SIZE, KEY_SIZE, press[2]);
         HudChrome.keyCap(graphics, font, "D", (KEY_SIZE + GAP) * 2, row2Y, KEY_SIZE, KEY_SIZE, press[3]);
         // Mouse buttons fill the grid width exactly so their edges line up with A and D.
         int mouseW = (gridW - GAP) / 2;
         drawCps(graphics, font, "LMB", KeystrokesTracker.leftCps(), 0, mouseY, mouseW, MOUSE_H, press[4]);
         drawCps(graphics, font, "RMB", KeystrokesTracker.rightCps(), gridW - mouseW, mouseY, mouseW, MOUSE_H, press[5]);
         pose.popMatrix();
      }
   }

   private static void animate(boolean[] down) {
      long now = System.nanoTime();
      float dt = lastNanos == 0L ? 0.0F : Math.min(0.1F, (now - lastNanos) / 1.0E9F);
      lastNanos = now;
      float step = dt / FADE;
      for (int i = 0; i < press.length; i++) {
         press[i] = down[i] ? Math.min(1.0F, press[i] + step) : Math.max(0.0F, press[i] - step);
         if (dt == 0.0F) {
            press[i] = down[i] ? 1.0F : 0.0F;
         }
      }
   }

   private static void drawCps(GuiGraphicsExtractor g, Font font, String button, int cps, int x, int y, int w, int h, float t) {
      HudChrome.keyBox(g, x, y, w, h, t);
      // Shows the button name while idle and the live CPS once you start clicking.
      String label = cps > 0 && HudOptions.on("keystrokes", "cps") ? cps + " CPS" : button;
      int color = HudChrome.lerpArgb(0xD8FFFFFF, 0xFFFFFFFF, t);
      int tw = font.width(label);
      int tx = x + Math.max(0, (w - tw + 1) / 2);
      int ty = y + Math.max(0, (h - 8) / 2);
      HudChrome.hudText(g, font, label, tx, ty, color, t > 0.5F);
   }
}
