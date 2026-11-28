package com.xclienthud;

import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.renderer.RenderPipelines;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.monster.Enemy;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.phys.EntityHitResult;
import net.minecraft.world.phys.HitResult.Type;

/**
 * The custom crosshair. Every shape is built as a list of rectangles, then drawn in two passes:
 * all outlines first, then all fills. Drawing them in pairs let one arm's outline cut a dark
 * notch through the arm next to it. The launcher's preview (CrosshairMark.tsx) uses the same
 * geometry, so what you set there is exactly what you get here.
 */
public final class CrosshairRenderer {
   private static final net.minecraft.resources.Identifier WHITE = net.minecraft.resources.Identifier.fromNamespaceAndPath("xclienthud", "textures/gui/white.png");
   private static final int ENEMY = 0xFFF43F5E;
   private static final int FRIENDLY = 0xFF22C55E;
   private static final int MAX_RECTS = 256;
   private static final int[] RECTS = new int[MAX_RECTS * 4];
   private static int count;

   private CrosshairRenderer() {
   }

   public static void draw(GuiGraphicsExtractor graphics) {
      if (ModMenuPrefs.on("crosshair")) {
         Minecraft mc = Minecraft.getInstance();
         if (mc != null && mc.player != null && mc.options != null) {
            boolean firstPerson = mc.options.getCameraType().isFirstPerson();
            if (firstPerson || ModMenuPrefs.crosshairShowInF5()) {
               int cx = graphics.guiWidth() / 2;
               int cy = graphics.guiHeight() / 2;
               drawAt(graphics, cx, cy);
               if (ModMenuPrefs.opt("crosshair_cooldown", false)) {
                  cooldownBar(graphics, mc, cx, cy);
               }
            }
         }
      }
   }

   public static void drawAt(GuiGraphicsExtractor graphics, int cx, int cy) {
      drawAt(
         graphics, cx, cy, ModMenuPrefs.crosshairStyle(), ModMenuPrefs.crosshairSize(), ModMenuPrefs.crosshairGap(),
         ModMenuPrefs.crosshairThickness(), withAlpha(resolveDrawColor(), ModMenuPrefs.crosshairOpacity()), ModMenuPrefs.crosshairOutline(),
         ModMenuPrefs.crosshairDot(), ModMenuPrefs.opt("crosshair_invert", false)
      );
   }

   /** Attack cooldown under the crosshair, shown only while it's recharging. */
   private static void cooldownBar(GuiGraphicsExtractor g, Minecraft mc, int cx, int cy) {
      float f = mc.player.getAttackStrengthScale(0.0F);
      if (f >= 1.0F) {
         return;
      }

      int w = 16;
      int y = cy + Math.max(6, ModMenuPrefs.crosshairSize() / 2 + 4);
      int x = cx - w / 2;
      g.fill(x - 1, y - 1, x + w + 1, y + 3, withAlpha(0xFF000000, 60 * ModMenuPrefs.crosshairOpacity() / 100));
      g.fill(x, y, x + Math.round(w * f), y + 2, withAlpha(ModMenuPrefs.resolveColor(ModMenuPrefs.crosshairColor()), ModMenuPrefs.crosshairOpacity()));
   }

   private static int withAlpha(int argb, int percent) {
      int a = (argb >>> 24) * Math.max(0, Math.min(100, percent)) / 100;
      return a << 24 | argb & 0xFFFFFF;
   }

   public static void drawAt(
      GuiGraphicsExtractor graphics, int cx, int cy, String style, int size, int gap, int thick, int color, boolean outline, boolean centerDot
   ) {
      drawAt(graphics, cx, cy, style, size, gap, thick, color, outline, centerDot, false);
   }

   public static void drawAt(GuiGraphicsExtractor graphics, int cx, int cy, String style, int size, int gap, int thick, int color, boolean outline) {
      drawAt(graphics, cx, cy, style, size, gap, thick, color, outline, ModMenuPrefs.crosshairDot());
   }

   public static void drawAt(
      GuiGraphicsExtractor graphics, int cx, int cy, String style, int size, int gap, int thick, int color, boolean outline, boolean centerDot,
      boolean invert
   ) {
      graphics.nextStratum();
      count = 0;
      int t = Math.max(0, thick);
      String st = style == null ? "cross" : style;
      // Thickness 0 hides the crosshair; size 0 leaves only the center dot.
      if (t <= 0) {
         return;
      }
      if (size <= 0 && !"dot".equals(st)) {
         if (centerDot || "crossdot".equals(st)) {
            dot(t);
         }
         st = "none";
      }
      switch (st) {
         case "none" -> {
         }
         case "dot" -> dot(Math.max(t, 2));
         case "circle" -> circle(size, t);
         case "box" -> box(size, gap, t, centerDot);
         case "arrow" -> arrow(size, gap, t);
         case "tshape" -> {
            tshape(size, gap, t);
            if (centerDot) {
               dot(t);
            }
         }
         case "xcross" -> {
            xcross(size, gap, t);
            if (centerDot) {
               dot(t);
            }
         }
         case "crossdot" -> {
            cross(size, gap, t);
            dot(t);
         }
         default -> {
            cross(size, gap, t);
            if (centerDot) {
               dot(t);
            }
         }
      }

      if (invert) {
         // Vanilla's look: the crosshair inverts whatever is behind it, so it never blends in.
         for (int i = 0; i < count; i++) {
            int o = i * 4;
            int rw = RECTS[o + 2] - RECTS[o], rh = RECTS[o + 3] - RECTS[o + 1];
            if (rw <= 0 || rh <= 0) {
               continue;
            }
            // The crosshair pipeline is textured: solid fills crash it ("Missing elements in vertex"), so blit a white texture.
            graphics.blit(RenderPipelines.CROSSHAIR, WHITE, cx + RECTS[o], cy + RECTS[o + 1], 0.0F, 0.0F, rw, rh, rw, rh);
         }

         return;
      }

      int outlineColor = withAlpha(ModMenuPrefs.resolveColor(ModMenuPrefs.crosshairOutlineColor()), (color >>> 24) * 100 / 255);
      if (outline) {
         for (int i = 0; i < count; i++) {
            int o = i * 4;
            graphics.fill(cx + RECTS[o] - 1, cy + RECTS[o + 1] - 1, cx + RECTS[o + 2] + 1, cy + RECTS[o + 3] + 1, outlineColor);
         }
      }

      for (int i = 0; i < count; i++) {
         int o = i * 4;
         graphics.fill(cx + RECTS[o], cy + RECTS[o + 1], cx + RECTS[o + 2], cy + RECTS[o + 3], color);
      }
   }

   /** The color the crosshair is drawn in right now, including the red/green target tint. */
   public static int resolveDrawColor() {
      int base = ModMenuPrefs.resolveColor(ModMenuPrefs.crosshairColor());
      if (!ModMenuPrefs.crosshairDynamic()) {
         return base;
      }

      Minecraft mc = Minecraft.getInstance();
      if (mc != null && mc.hitResult != null && mc.hitResult.getType() == Type.ENTITY && mc.hitResult instanceof EntityHitResult ehr) {
         Entity entity = ehr.getEntity();
         if (entity instanceof Player p && p != mc.player || entity instanceof Enemy) {
            return ENEMY;
         }

         return entity instanceof LivingEntity ? FRIENDLY : base;
      }

      return base;
   }

   private static void rect(int x0, int y0, int x1, int y1) {
      if (x1 > x0 && y1 > y0 && count < MAX_RECTS) {
         int o = count * 4;
         RECTS[o] = x0;
         RECTS[o + 1] = y0;
         RECTS[o + 2] = x1;
         RECTS[o + 3] = y1;
         count++;
      }
   }

   private static void cross(int size, int gap, int t) {
      int span = Math.max(3, size | 1);
      int radius = span / 2;
      int gapHalf = Math.min(Math.max(0, gap) / 2, Math.max(0, radius - 1));
      int arm = Math.max(1, radius - gapHalf);
      int x0 = -t / 2;
      int outer = gapHalf + arm;
      if (gapHalf <= 0) {
         rect(x0, -outer, x0 + t, outer + 1);
         rect(-outer, x0, outer + 1, x0 + t);
      } else {
         rect(x0, -outer, x0 + t, -gapHalf);
         rect(x0, gapHalf + 1, x0 + t, outer + 1);
         rect(-outer, x0, -gapHalf, x0 + t);
         rect(gapHalf + 1, x0, outer + 1, x0 + t);
      }
   }

   /** Cross without the top arm. */
   private static void tshape(int size, int gap, int t) {
      int span = Math.max(3, size | 1);
      int radius = span / 2;
      int gapHalf = Math.min(Math.max(0, gap) / 2, Math.max(0, radius - 1));
      int x0 = -t / 2;
      int outer = radius;
      rect(x0, gapHalf + (gapHalf > 0 ? 1 : 0), x0 + t, outer + 1);
      if (gapHalf <= 0) {
         rect(-outer, x0, outer + 1, x0 + t);
      } else {
         rect(-outer, x0, -gapHalf, x0 + t);
         rect(gapHalf + 1, x0, outer + 1, x0 + t);
      }
   }

   /** Diagonal cross: four arms built from t x t steps. */
   private static void xcross(int size, int gap, int t) {
      int radius = Math.max(2, size / 2) * 7 / 10;
      int start = Math.max(1, gap / 2 * 7 / 10);
      int x0 = -t / 2;
      for (int k = start; k <= radius; k++) {
         rect(k + x0, k + x0, k + x0 + t, k + x0 + t);
         rect(-k + x0, k + x0, -k + x0 + t, k + x0 + t);
         rect(k + x0, -k + x0, k + x0 + t, -k + x0 + t);
         rect(-k + x0, -k + x0, -k + x0 + t, -k + x0 + t);
      }
   }

   private static void dot(int d) {
      int x0 = -d / 2;
      rect(x0, x0, x0 + d, x0 + d);
   }

   private static void box(int size, int gap, int t, boolean centerDot) {
      int half = Math.max(2, size / 2);
      rect(-half, -half, half + 1, -half + t);
      rect(-half, half - t + 1, half + 1, half + 1);
      rect(-half, -half, -half + t, half + 1);
      rect(half - t + 1, -half, half + 1, half + 1);
      if (centerDot) {
         dot(t);
      }
   }

   private static void arrow(int size, int gap, int t) {
      int half = Math.max(3, size / 2);
      int x0 = -t / 2;
      rect(x0, -gap / 2, x0 + t, half + 1);
      for (int i = 0; i < half; i++) {
         int w = 1 + i;
         rect(-w, -half + i, w + 1, -half + i + t);
      }
   }

   /** Ring as one run per row side instead of one rect per pixel (hundreds of fills a frame). */
   private static void circle(int size, int t) {
      int outer = Math.max(2, size / 2);
      int inner = Math.max(0, outer - t);
      // Pixel centers within half a pixel of the ring, so it has no one-pixel bumps at the axes.
      int outer2 = outer * outer + outer;
      int inner2 = inner == 0 ? 0 : inner * inner - inner + 1;
      for (int y = -outer; y <= outer; y++) {
         int runStart = Integer.MIN_VALUE;
         for (int x = -outer; x <= outer + 1; x++) {
            int d2 = x * x + y * y;
            boolean in = x <= outer && d2 <= outer2 && d2 >= inner2;
            if (in && runStart == Integer.MIN_VALUE) {
               runStart = x;
            } else if (!in && runStart != Integer.MIN_VALUE) {
               rect(runStart, y, x, y + 1);
               runStart = Integer.MIN_VALUE;
            }
         }
      }
   }
}
