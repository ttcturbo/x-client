package com.xclienthud;

import com.mojang.blaze3d.platform.NativeImage;
import java.util.HashMap;
import java.util.Locale;
import java.util.Map;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.renderer.RenderPipelines;
import net.minecraft.client.renderer.texture.DynamicTexture;
import net.minecraft.resources.Identifier;
import org.joml.Matrix3x2fStack;

public final class HudChrome {
   public static final int PANEL_BG = -1207433202;
   public static final int ARMOR_BG = 1493172224;
   public static final int KEYSTROKES_BG = -1945630706;
   public static final int KEY_BG = 1929379840;
   public static final int KEY_BORDER = 620756991;
   public static final int ARMOR_BORDER = 352321535;
   public static final int PAD_X = 10;
   public static final int PAD_Y = 8;
   public static final int ARMOR_PAD_X = 8;
   public static final int ARMOR_PAD_Y = 6;
   private static final float PANEL_RADIUS = 6.0F;
   private static final int MAX_CORNER_TEXTURES = 64;
   private static final Map<Long, Identifier> CORNERS = new HashMap<>();
   private static boolean cornersBroken;

   private HudChrome() {
   }

   public static int accentBorder(float mix) {
      int accent = ModMenuPrefs.accentArgb() & 16777215;
      int a = Math.max(0, Math.min(255, Math.round(mix * 255.0F)));
      return a << 24 | accent;
   }

   public static int accentFill(float alpha) {
      int accent = ModMenuPrefs.accentArgb() & 16777215;
      int a = Math.max(0, Math.min(255, Math.round(alpha * 255.0F)));
      return a << 24 | accent;
   }

   public static int accentBright(float alpha) {
      int accent = ModMenuPrefs.accentArgb();
      int r = Math.min(255, (accent >> 16 & 0xFF) + 40);
      int g = Math.min(255, (accent >> 8 & 0xFF) + 40);
      int b = Math.min(255, (accent & 0xFF) + 40);
      int a = Math.max(0, Math.min(255, Math.round(alpha * 255.0F)));
      return a << 24 | r << 16 | g << 8 | b;
   }

   public static void panel(GuiGraphicsExtractor g, int x, int y, int w, int h) {
      panel(g, x, y, w, h, -1207433202, accentBorder(0.28F));
   }

   /** Every HUD panel: same rounded, hairline-edged box as Keystrokes and Armor. */
   public static void panel(GuiGraphicsExtractor g, int x, int y, int w, int h, int bg, int border) {
      hudBox(g, x, y, w, h, PANEL_RADIUS, bg);
   }

   /** Glass Mode (Right Shift > Visuals): HUD panels look like frosted glass. */
   public static boolean glass() {
      return ModMenuPrefs.on("glass_mode");
   }

   /**
    * The look shared by every HUD box. {@code bg}'s alpha is the panel's opacity setting; the colors
    * come from the style, so all HUDs match.
    *
    * Default (Lunar style): a flat, dark, see-through card with small corners, a soft shadow and a
    * hairline edge, no colored border.
    * Glass: a lighter frosted card with bigger corners, a white rim, a bright sheen across the top
    * and a deeper shadow, like the new iPhone icons.
    */
   public static void hudBox(GuiGraphicsExtractor g, int x, int y, int w, int h, float radius, int bg) {
      if (w <= 0 || h <= 0) {
         return;
      }

      // 0.7 is the default opacity; scale everything from there so the slider still works.
      float op = Math.min(1.25F, (bg >>> 24) / 255.0F / 0.7F);
      if (op <= 0.01F) {
         return;
      }

      if (!glass()) {
         float r = Math.min(radius, 4.0F);
         smoothBox(g, x, y + 1, w, h, r, 0.0F, withAlpha(0, 0.18F * op), 0);
         smoothBox(g, x, y, w, h, r, 0.5F, withAlpha(0x0A0A0D, Math.min(0.92F, 0.6F * op)), withAlpha(0xFFFFFF, 0.08F * op));
         // Faint light along the top edge gives the card a little depth.
         int ri = Math.round(r);
         g.fill(x + ri, y + 1, x + w - ri, y + 2, withAlpha(0xFFFFFF, 0.05F * op));
         return;
      }

      // iOS-style glass: everything anti-aliased and rounded, no hard 1-pixel lines (those looked
      // doubled and jagged at HUD scale), and every highlight stays inside the rounded corners.
      float r = Math.min(Math.max(radius * 1.5F, 6.0F), Math.min(w, h) / 2.0F);
      // Soft drop shadow, two layers so its edge fades instead of stepping.
      smoothBox(g, x - 1, y + 1, w + 2, h + 2, r + 1.0F, 0.0F, withAlpha(0, 0.10F * op), 0);
      smoothBox(g, x, y + 1, w, h, r, 0.0F, withAlpha(0, 0.16F * op), 0);
      // Frosted body with a thin bright rim.
      smoothBox(g, x, y, w, h, r, 0.5F, withAlpha(0x1C2029, Math.min(0.82F, 0.40F * op)), withAlpha(0xFFFFFF, Math.min(0.55F, 0.30F * op)));
      // Light catching the top: two stacked rounded highlights fake a smooth top-to-middle fade.
      float hr = Math.max(0.0F, r - 1.0F);
      int hw = w - 2;
      int h1 = Math.max(2, Math.round(h * 0.5F));
      int h2 = Math.max(2, Math.round(h * 0.28F));
      smoothBox(g, x + 1, y + 1, hw, h1, Math.min(hr, h1 / 2.0F), 0.0F, withAlpha(0xFFFFFF, Math.min(0.10F, 0.055F * op)), 0);
      smoothBox(g, x + 1, y + 1, hw, h2, Math.min(hr, h2 / 2.0F), 0.0F, withAlpha(0xFFFFFF, Math.min(0.10F, 0.05F * op)), 0);
   }

   public static void roundFill(GuiGraphicsExtractor g, int x, int y, int w, int h, int radius, int color) {
      if (w > 0 && h > 0) {
         int r = Math.max(0, Math.min(radius, Math.min(w, h) / 2));
         if (r <= 1) {
            g.fill(x, y, x + w, y + h, color);
         } else {
            if (h > r * 2) {
               g.fill(x, y + r, x + w, y + h - r, color);
            }

            for (int row = 0; row < r; row++) {
               int insetTop = roundInset(row, h, r);
               g.fill(x + insetTop, y + row, x + w - insetTop, y + row + 1, color);
               int bot = h - 1 - row;
               int insetBot = roundInset(bot, h, r);
               g.fill(x + insetBot, y + bot, x + w - insetBot, y + bot + 1, color);
            }
         }
      }
   }

   public static void roundPanel(GuiGraphicsExtractor g, int x, int y, int w, int h, int radius, int fill, int border) {
      if (border != 0) {
         roundFill(g, x, y, w, h, radius, border);
         roundFill(g, x + 1, y + 1, w - 2, h - 2, Math.max(0, radius - 1), fill);
      } else {
         roundFill(g, x, y, w, h, radius, fill);
      }
   }

   /**
    * Anti-aliased rounded box. Drawn at screen-pixel resolution (not GUI units) so the corners
    * stay smooth at any GUI or HUD scale. Fill and border never overlap, so translucent colors
    * blend correctly. {@code r} and {@code borderW} are in GUI units; borderW 0 means no border.
    */
   public static void smoothBox(GuiGraphicsExtractor g, int x, int y, int w, int h, float r, float borderW, int fill, int border) {
      if (w <= 0 || h <= 0) {
         return;
      }

      Matrix3x2fStack pose = g.pose();
      float px = (float)Minecraft.getInstance().getWindow().getGuiScale() * Math.abs(pose.m00());
      // 3 sub-pixels per GUI unit already looks smooth; 4 added ~80% more corner fills per frame.
      int k = Math.max(1, Math.min(3, Math.round(px)));
      int W = w * k;
      int H = h * k;
      float R = Math.max(0.0F, Math.min(r * k, Math.min(W, H) / 2.0F));
      int B = borderW <= 0.0F || border == 0 ? 0 : Math.max(1, Math.round(borderW * k));
      int Rc = (int)Math.ceil(R);
      pose.pushMatrix();
      pose.translate(x, y);
      pose.scale(1.0F / k, 1.0F / k);
      Identifier corners = Rc > 0 && Rc >= B && 2 * Rc <= Math.min(W, H) ? cornerTexture(R, B, Rc) : null;
      if (corners != null) {
         bakedBox(g, corners, W, H, Rc, B, fill, border);
         pose.popMatrix();
         return;
      }

      int[] fillA = new int[Rc];
      int[] borderA = new int[Rc];

      // Straight middle band as 3 rects total, not 3 per sub-pixel row (that was thousands of
      // fills per frame across the HUD). Rows here are always inside the border when R >= B.
      int midTop = Math.min(Rc, H);
      int midBot = Math.max(midTop, H - Rc);
      if (midBot > midTop) {
         if (B > 0 && Rc >= B) {
            g.fill(0, midTop, B, midBot, border);
            g.fill(W - B, midTop, W, midBot, border);
            g.fill(B, midTop, W - B, midBot, fill);
         } else {
            for (int j = midTop; j < midBot; j++) {
               boolean inner = j >= B && j < H - B;
               if (inner) {
                  if (B > 0) {
                     g.fill(0, j, B, j + 1, border);
                     g.fill(W - B, j, W, j + 1, border);
                  }
                  g.fill(B, j, W - B, j + 1, fill);
               } else {
                  g.fill(0, j, W, j + 1, border);
               }
            }
         }
      }

      for (int j = 0; j < H; j++) {
         if (j == midTop && midBot > midTop) {
            j = midBot - 1;
            continue;
         }
         boolean inner = j >= B && j < H - B;

         // Corner rows: per-pixel coverage of the outer and inner (inset by B) rounded rects.
         float py = j + 0.5F;
         float dy = j < Rc ? R - py : py - (H - R);
         for (int i = 0; i < Rc; i++) {
            float dx = R - (i + 0.5F);
            float d = (float)Math.sqrt(Math.max(0.0F, dx) * Math.max(0.0F, dx) + Math.max(0.0F, dy) * Math.max(0.0F, dy));
            float outer = clamp01(R - d + 0.5F);
            float in = B == 0 ? outer : clamp01(R - B - d + 0.5F);
            fillA[i] = Math.round(in * 255.0F);
            borderA[i] = Math.round(Math.max(0.0F, outer - in) * 255.0F);
         }

         emitRuns(g, j, fillA, borderA, Rc, fill, border, false, W);
         emitRuns(g, j, fillA, borderA, Rc, fill, border, true, W);
         if (W - 2 * Rc > 0) {
            g.fill(Rc, j, W - Rc, j + 1, inner ? fill : border);
         }
      }

      pose.popMatrix();
   }

   /**
    * Same picture as the row-by-row path below, in about 15 draws instead of about 140. The HUD runs
    * this for every key and armor card on every frame, so it was costing real frames at 240 FPS.
    */
   private static void bakedBox(GuiGraphicsExtractor g, Identifier tex, int W, int H, int Rc, int B, int fill, int border) {
      int S = Rc * 2;
      for (int layer = 0; layer < (B > 0 ? 2 : 1); layer++) {
         int color = layer == 0 ? fill : border;
         int u = layer * S;
         g.blit(RenderPipelines.GUI_TEXTURED, tex, 0, 0, u, 0.0F, Rc, Rc, S * 2, S, color);
         g.blit(RenderPipelines.GUI_TEXTURED, tex, W - Rc, 0, u + Rc, 0.0F, Rc, Rc, S * 2, S, color);
         g.blit(RenderPipelines.GUI_TEXTURED, tex, 0, H - Rc, u, Rc, Rc, Rc, S * 2, S, color);
         g.blit(RenderPipelines.GUI_TEXTURED, tex, W - Rc, H - Rc, u + Rc, Rc, Rc, Rc, S * 2, S, color);
      }

      if (W > S) {
         g.fill(Rc, B, W - Rc, Rc, fill);
         g.fill(Rc, H - Rc, W - Rc, H - B, fill);
         if (B > 0) {
            g.fill(Rc, 0, W - Rc, B, border);
            g.fill(Rc, H - B, W - Rc, H, border);
         }
      }

      if (H > S) {
         g.fill(B, Rc, W - B, H - Rc, fill);
         if (B > 0) {
            g.fill(0, Rc, B, H - Rc, border);
            g.fill(W - B, Rc, W, H - Rc, border);
         }
      }
   }

   /** Rounded square mask, once per size: fill coverage on the left half, border on the right. */
   private static Identifier cornerTexture(float R, int B, int Rc) {
      if (cornersBroken) {
         return null;
      }

      long key = (long)Math.round(R * 16.0F) << 16 | B;
      Identifier id = CORNERS.get(key);
      if (id != null || CORNERS.size() >= MAX_CORNER_TEXTURES) {
         return id;
      }

      try {
         int S = Rc * 2;
         NativeImage image = new NativeImage(S * 2, S, false);
         for (int j = 0; j < S; j++) {
            for (int i = 0; i < S; i++) {
               float dx = Math.max(0.0F, R - (Math.min(i, S - 1 - i) + 0.5F));
               float dy = Math.max(0.0F, R - (Math.min(j, S - 1 - j) + 0.5F));
               float d = (float)Math.sqrt(dx * dx + dy * dy);
               float outer = clamp01(R - d + 0.5F);
               float in = B == 0 ? outer : clamp01(R - B - d + 0.5F);
               image.setPixel(i, j, Math.round(in * 255.0F) << 24 | 0xFFFFFF);
               image.setPixel(S + i, j, Math.round(Math.max(0.0F, outer - in) * 255.0F) << 24 | 0xFFFFFF);
            }
         }

         Identifier created = Identifier.fromNamespaceAndPath("xclienthud", "generated/corner_" + Long.toHexString(key));
         Minecraft.getInstance().getTextureManager().register(created, new DynamicTexture(created::toString, image));
         CORNERS.put(key, created);
         return created;
      } catch (Throwable t) {
         cornersBroken = true;
         return null;
      }
   }

   private static void emitRuns(GuiGraphicsExtractor g, int j, int[] fillA, int[] borderA, int n, int fill, int border, boolean mirror, int W) {
      int start = 0;
      while (start < n) {
         int end = start + 1;
         while (end < n && fillA[end] == fillA[start] && borderA[end] == borderA[start]) {
            end++;
         }

         int x0 = mirror ? W - end : start;
         int x1 = mirror ? W - start : end;
         if (fillA[start] > 0) {
            g.fill(x0, j, x1, j + 1, applyAlpha(fill, fillA[start] / 255.0F));
         }
         if (borderA[start] > 0 && border != 0) {
            g.fill(x0, j, x1, j + 1, applyAlpha(border, borderA[start] / 255.0F));
         }
         start = end;
      }
   }

   private static float clamp01(float v) {
      return v < 0.0F ? 0.0F : (v > 1.0F ? 1.0F : v);
   }

   /** Blends two ARGB colors; t=0 gives a, t=1 gives b. */
   public static int lerpArgb(int a, int b, float t) {
      t = clamp01(t);
      int aa = a >>> 24, ar = a >> 16 & 0xFF, ag = a >> 8 & 0xFF, ab = a & 0xFF;
      int ba = b >>> 24, br = b >> 16 & 0xFF, bg = b >> 8 & 0xFF, bb = b & 0xFF;
      return Math.round(aa + (ba - aa) * t) << 24 | Math.round(ar + (br - ar) * t) << 16 | Math.round(ag + (bg - ag) * t) << 8 | Math.round(ab + (bb - ab) * t);
   }

   public static void circle(GuiGraphicsExtractor g, int x, int y, int size, int color) {
      roundFill(g, x, y, size, size, size / 2, color);
   }

   private static int roundInset(int row, int h, int r) {
      int dist;
      if (row < r) {
         dist = r - row;
      } else {
         if (row < h - r) {
            return 0;
         }

         dist = row - (h - 1 - r);
      }

      double dy = dist - 0.5;
      double dx = Math.sqrt(Math.max(0.0, (double)r * r - dy * dy));
      return (int)Math.floor(r - dx);
   }

   public static void toggleSwitch(GuiGraphicsExtractor g, int x, int y, boolean on) {
      int w = 38;
      int h = 20;
      int fill = on ? accentFill(0.95F) : -12961212;
      roundFill(g, x, y, w, h, h / 2, fill);
      int knob = 16;
      int kx = on ? x + w - knob - 2 : x + 2;
      // Dark knob on a light accent (white, yellow...) so on and off never look alike.
      int a = ModMenuPrefs.accentArgb();
      float lum = ((a >> 16 & 0xFF) * 0.299F + (a >> 8 & 0xFF) * 0.587F + (a & 0xFF) * 0.114F) / 255.0F;
      circle(g, kx, y + 2, knob, on && lum > 0.6F ? 0xFF101014 : -1);
   }

   public static void dashedOutline(GuiGraphicsExtractor g, int x, int y, int w, int h, int color, boolean selected) {
      int thick = selected ? 2 : 1;
      g.fill(x, y, x + w, y + thick, color);
      g.fill(x, y + h - thick, x + w, y + h, color);
      g.fill(x, y, x + thick, y + h, color);
      g.fill(x + w - thick, y, x + w, y + h, color);
      if (selected) {
         g.fill(x - 1, y - 1, x + w + 1, y, accentFill(0.35F));
         g.fill(x - 1, y + h, x + w + 1, y + h + 1, accentFill(0.35F));
      }
   }

   /**
    * HUD text. With Text Outline on, a thin dark ring (about 1.5 screen pixels at any GUI or HUD
    * scale) replaces the drop shadow so text reads on any background.
    */
   public static void hudText(GuiGraphicsExtractor g, Font font, String text, int x, int y, int color, boolean shadow) {
      // On glass the background can be bright, so text always gets a shadow.
      shadow = shadow || glass();
      if (!ModMenuPrefs.on("text_outline")) {
         g.text(font, text, x, y, color, shadow);
         return;
      }

      Matrix3x2fStack pose = g.pose();
      float px = (float)Minecraft.getInstance().getWindow().getGuiScale() * Math.abs(pose.m00());
      float o = Math.max(0.3F, Math.min(1.0F, 1.5F / Math.max(0.01F, px)));
      int outline = Math.round((color >>> 24) * 0.9F) << 24;
      for (int i = 0; i < 8; i++) {
         float a = (float)(Math.PI / 4.0 * i);
         pose.pushMatrix();
         pose.translate((float)Math.cos(a) * o, (float)Math.sin(a) * o);
         g.text(font, text, x, y, outline, false);
         pose.popMatrix();
      }

      g.text(font, text, x, y, color, false);
   }

   public static void labelUpper(GuiGraphicsExtractor g, Font font, String text, int x, int y) {
      hudText(g, font, text.toUpperCase(Locale.ROOT), x, y, accentBright(0.85F), false);
   }

   public static void keyCap(GuiGraphicsExtractor g, Font font, String label, int x, int y, int w, int h, boolean pressed) {
      keyCap(g, font, label, x, y, w, h, pressed ? 1.0F : 0.0F);
   }

   /** Rounded, anti-aliased key. {@code press} 0..1 fades between idle and pressed looks. */
   public static void keyCap(GuiGraphicsExtractor g, Font font, String label, int x, int y, int w, int h, float press) {
      keyBox(g, x, y, w, h, press);
      int color = lerpArgb(0xD8FFFFFF, 0xFFFFFFFF, press);
      int tw = font.width(label);
      int tx = x + Math.max(0, (w - tw + 1) / 2);
      int ty = y + Math.max(0, (h - 8) / 2);
      hudText(g, font, label, tx, ty, color, press > 0.5F);
   }

   /** A key or CPS button: dark card (or a glass tile in Glass Mode) that fills with the accent when pressed. */
   public static void keyBox(GuiGraphicsExtractor g, int x, int y, int w, int h, float press) {
      if (glass()) {
         int bg = lerpArgb(0x5C262B36, accentFill(0.75F), press);
         int border = lerpArgb(0x6BFFFFFF, accentBright(0.95F), press);
         smoothBox(g, x, y, w, h, 6.0F, 0.5F, bg, border);
         if (h > 6) {
            g.fillGradient(x + 2, y + 2, x + w - 2, y + h / 2, lerpArgb(0x38FFFFFF, 0x20FFFFFF, press), 0x00FFFFFF);
         }
         return;
      }

      int bg = lerpArgb(0x8C0A0A0D, accentFill(0.75F), press);
      int border = lerpArgb(0x1AFFFFFF, accentBright(0.9F), press);
      smoothBox(g, x, y, w, h, 3.5F, 0.5F, bg, border);
   }

   public static int applyAlpha(int argb, float opacity) {
      float o = Math.max(0.0F, Math.min(1.0F, opacity));
      int a = Math.round((argb >>> 24 & 0xFF) * o) & 0xFF;
      return a << 24 | argb & 16777215;
   }

   public static int withAlpha(int rgb, float alpha) {
      int a = Math.max(0, Math.min(255, Math.round(alpha * 255.0F))) & 0xFF;
      return a << 24 | rgb & 16777215;
   }

   public static void centerGuides(GuiGraphicsExtractor g, int guiW, int guiH) {
      int cx = guiW / 2;
      int cy = guiH / 2;
      int line = withAlpha(16777215, 0.22F);
      int accent = accentFill(0.35F);
      g.fill(0, cy, guiW, cy + 1, line);
      g.fill(cx, 0, cx + 1, guiH, line);
      g.fill(cx - 6, cy, cx + 7, cy + 1, accent);
      g.fill(cx, cy - 6, cx + 1, cy + 7, accent);
   }
}
