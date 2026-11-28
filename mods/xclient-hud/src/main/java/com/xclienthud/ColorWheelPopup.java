package com.xclienthud;

import com.mojang.blaze3d.platform.InputConstants;
import com.mojang.blaze3d.platform.NativeImage;
import java.util.function.Consumer;
import java.util.function.IntSupplier;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.renderer.RenderPipelines;
import net.minecraft.client.renderer.texture.DynamicTexture;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.Style;
import net.minecraft.resources.Identifier;

/**
 * Pick any color: drag around a hue/saturation wheel, set brightness on the bar under it,
 * or type an exact hex code. Every change applies live through {@code onChange}.
 * Coordinates are the owning screen's (already scaled) GUI coordinates.
 */
final class ColorWheelPopup {
   static final int W = 184;
   static final int H = 222;
   private static final int WHEEL = 120;
   private static final int TEX = 240;
   private static final Identifier WHEEL_TEX = Identifier.fromNamespaceAndPath("xclienthud", "dynamic/color_wheel");
   private static boolean wheelReady;

   private static final int CARD = 0xF6141419;
   private static final int EDGE = 0x24FFFFFF;
   private static final int FIELD = 0x16FFFFFF;
   private static final int TEXT = 0xFFF4F4F7;
   private static final int SOFT = 0xFFC4C4CE;
   private static final int MUTE = 0xFF7E7E8A;
   private static final int BAD = 0xFFF43F5E;

   private final String title;
   private final Consumer<String> onChange;
   private final Font font;
   private final Style style;
   private float hue;
   private float sat;
   private float val;
   private String hex;
   private boolean hexBad;
   private int dragging; // 0 none, 1 wheel, 2 brightness
   int x;
   int y;

   ColorWheelPopup(String title, int startRgb, Font font, Style style, Consumer<String> onChange) {
      this.title = title;
      this.font = font;
      this.style = style;
      this.onChange = onChange;
      float[] hsb = java.awt.Color.RGBtoHSB(startRgb >> 16 & 0xFF, startRgb >> 8 & 0xFF, startRgb & 0xFF, null);
      this.hue = hsb[0];
      this.sat = hsb[1];
      this.val = hsb[2];
      this.hex = String.format("%06X", startRgb & 0xFFFFFF);
   }

   int rgb() {
      return java.awt.Color.HSBtoRGB(this.hue, this.sat, this.val) & 0xFFFFFF;
   }

   /** Places the popup next to (x, y), kept inside the given area. */
   void place(int ax, int ay, int areaX, int areaY, int areaW, int areaH) {
      this.x = Math.max(areaX + 4, Math.min(ax, areaX + areaW - W - 4));
      this.y = Math.max(areaY + 4, Math.min(ay, areaY + areaH - H - 4));
   }

   boolean contains(double mx, double my) {
      return mx >= this.x && my >= this.y && mx < this.x + W && my < this.y + H;
   }

   /** Mini wheel for a "custom color" swatch. */
   static void swatch(GuiGraphicsExtractor g, int x, int y, int size) {
      ensureWheel();
      g.blit(RenderPipelines.GUI_TEXTURED, WHEEL_TEX, x, y, 0.0F, 0.0F, size, size, size, size);
   }

   private static void ensureWheel() {
      if (wheelReady) {
         return;
      }

      NativeImage img = new NativeImage(NativeImage.Format.RGBA, TEX, TEX, false);
      float r = TEX / 2.0F;
      for (int py = 0; py < TEX; py++) {
         for (int px = 0; px < TEX; px++) {
            float dx = px + 0.5F - r;
            float dy = py + 0.5F - r;
            float d = (float)Math.sqrt(dx * dx + dy * dy) / r;
            int argb;
            if (d > 1.0F) {
               argb = 0;
            } else {
               float h = (float)(Math.atan2(dy, dx) / (Math.PI * 2.0));
               if (h < 0.0F) {
                  h += 1.0F;
               }
               int c = java.awt.Color.HSBtoRGB(h, d, 1.0F) & 0xFFFFFF;
               // Soft one-pixel edge.
               float edge = Math.min(1.0F, (1.0F - d) * r);
               argb = Math.round(edge * 255.0F) << 24 | c;
            }
            img.setPixel(px, py, argb);
         }
      }

      DynamicTexture tex = new DynamicTexture(() -> "X Client color wheel", img);
      Minecraft.getInstance().getTextureManager().register(WHEEL_TEX, tex);
      tex.upload();
      wheelReady = true;
   }

   void render(GuiGraphicsExtractor g, int mx, int my) {
      ensureWheel();
      HudChrome.smoothBox(g, this.x - 1, this.y + 2, W + 2, H + 2, 11.0F, 0.0F, 0x70000000, 0);
      HudChrome.smoothBox(g, this.x, this.y, W, H, 10.0F, 0.5F, CARD, EDGE);
      this.text(g, this.title, this.x + 12, this.y + 11, TEXT);
      this.text(g, "x", this.x + W - 16, this.y + 10, this.closeHover(mx, my) ? TEXT : MUTE);

      // Wheel, darkened by the brightness setting.
      int wx = this.wheelX();
      int wy = this.wheelY();
      int v = Math.round(this.val * 255.0F);
      g.blit(RenderPipelines.GUI_TEXTURED, WHEEL_TEX, wx, wy, 0.0F, 0.0F, WHEEL, WHEEL, WHEEL, WHEEL, 0xFF000000 | v << 16 | v << 8 | v);
      double ang = this.hue * Math.PI * 2.0;
      int kx = wx + WHEEL / 2 + (int)Math.round(Math.cos(ang) * this.sat * (WHEEL / 2.0 - 1));
      int ky = wy + WHEEL / 2 + (int)Math.round(Math.sin(ang) * this.sat * (WHEEL / 2.0 - 1));
      HudChrome.smoothBox(g, kx - 5, ky - 5, 10, 10, 5.0F, 1.5F, 0xFF000000 | this.rgb(), this.val > 0.6F ? 0xFF101014 : 0xFFFFFFFF);

      // Brightness bar: black to the full-brightness color.
      int bx = this.barX();
      int by = this.barY();
      int full = java.awt.Color.HSBtoRGB(this.hue, this.sat, 1.0F) & 0xFFFFFF;
      for (int i = 0; i < WHEEL; i++) {
         float f = i / (float)(WHEEL - 1);
         int c = java.awt.Color.HSBtoRGB(this.hue, this.sat, f) & 0xFFFFFF;
         g.fill(bx + i, by, bx + i + 1, by + 8, 0xFF000000 | c);
      }
      g.fill(bx - 1, by - 1, bx + WHEEL + 1, by, EDGE);
      g.fill(bx - 1, by + 8, bx + WHEEL + 1, by + 9, EDGE);
      int knobX = bx + Math.round(this.val * (WHEEL - 1));
      HudChrome.smoothBox(g, knobX - 2, by - 3, 5, 14, 2.0F, 1.0F, 0xFF000000 | full, 0xFFFFFFFF);

      // Hex field + preview.
      int fy = by + 18;
      int fx = this.x + 12;
      int fw = W - 24 - 26;
      HudChrome.smoothBox(g, fx, fy, fw, 20, 5.0F, 0.5F, FIELD, this.hexBad ? BAD : 0x55FFFFFF);
      boolean caret = System.currentTimeMillis() / 500L % 2L == 0L;
      this.text(g, "#" + this.hex + (caret ? "|" : ""), fx + 7, fy + 7, this.hexBad ? BAD : TEXT);
      HudChrome.smoothBox(g, fx + fw + 6, fy, 20, 20, 5.0F, 0.5F, 0xFF000000 | this.rgb(), 0x55FFFFFF);
      this.text(g, "Type a hex code, Enter to apply", fx, fy + 26, MUTE);
   }

   private int wheelX() {
      return this.x + (W - WHEEL) / 2;
   }

   private int wheelY() {
      return this.y + 28;
   }

   private int barX() {
      return this.wheelX();
   }

   private int barY() {
      return this.wheelY() + WHEEL + 10;
   }

   private boolean closeHover(double mx, double my) {
      return mx >= this.x + W - 22 && mx < this.x + W - 4 && my >= this.y + 4 && my < this.y + 24;
   }

   /** Returns false when the popup should close. */
   boolean mouseClicked(double mx, double my) {
      if (this.closeHover(mx, my)) {
         return false;
      }

      double cx = this.wheelX() + WHEEL / 2.0;
      double cy = this.wheelY() + WHEEL / 2.0;
      if (Math.hypot(mx - cx, my - cy) <= WHEEL / 2.0 + 3) {
         this.dragging = 1;
         this.drag(mx, my);
      } else if (mx >= this.barX() - 4 && mx < this.barX() + WHEEL + 4 && my >= this.barY() - 4 && my < this.barY() + 12) {
         this.dragging = 2;
         this.drag(mx, my);
      }
      return true;
   }

   void drag(double mx, double my) {
      if (this.dragging == 1) {
         double dx = mx - (this.wheelX() + WHEEL / 2.0);
         double dy = my - (this.wheelY() + WHEEL / 2.0);
         float h = (float)(Math.atan2(dy, dx) / (Math.PI * 2.0));
         this.hue = h < 0.0F ? h + 1.0F : h;
         this.sat = (float)Math.min(1.0, Math.hypot(dx, dy) / (WHEEL / 2.0));
         if (this.val < 0.05F) {
            // Picking a hue on a black wheel would do nothing visible.
            this.val = 1.0F;
         }
         this.emit();
      } else if (this.dragging == 2) {
         this.val = (float)Math.max(0.0, Math.min(1.0, (mx - this.barX()) / (WHEEL - 1)));
         this.emit();
      }
   }

   boolean isDragging() {
      return this.dragging != 0;
   }

   void release() {
      this.dragging = 0;
   }

   private void emit() {
      this.hex = String.format("%06X", this.rgb());
      this.hexBad = false;
      this.onChange.accept(String.format("#%06x", this.rgb()));
   }

   /** Returns false when the popup should close (Escape). */
   boolean keyPressed(int key, int modifiers) {
      if (key == InputConstants.KEY_ESCAPE) {
         return false;
      }
      if (key == InputConstants.KEY_BACKSPACE) {
         if (!this.hex.isEmpty()) {
            this.hex = this.hex.substring(0, this.hex.length() - 1);
         }
         this.hexBad = false;
      } else if (key == InputConstants.KEY_RETURN || key == InputConstants.KEY_NUMPADENTER) {
         if (!this.applyHex()) {
            this.hexBad = true;
         }
      } else if ((modifiers & InputConstants.MOD_CONTROL) != 0 && key == InputConstants.KEY_V) {
         String clip = Minecraft.getInstance().keyboardHandler.getClipboard();
         if (clip != null) {
            this.hex = "";
            for (char c : clip.trim().toCharArray()) {
               this.typed(c);
            }
            this.applyHex();
         }
      } else if ((modifiers & InputConstants.MOD_CONTROL) != 0 && key == InputConstants.KEY_C) {
         Minecraft.getInstance().keyboardHandler.setClipboard("#" + String.format("%06X", this.rgb()));
      }
      return true;
   }

   void typed(char c) {
      if (c == '#') {
         return;
      }
      if (Character.digit(c, 16) >= 0 && this.hex.length() < 6) {
         this.hex = this.hex + Character.toUpperCase(c);
         this.hexBad = false;
         if (this.hex.length() == 6) {
            this.applyHex();
         }
      }
   }

   /** #RGB or #RRGGBB. */
   private boolean applyHex() {
      String h = this.hex;
      if (h.length() == 3) {
         h = "" + h.charAt(0) + h.charAt(0) + h.charAt(1) + h.charAt(1) + h.charAt(2) + h.charAt(2);
      }
      if (h.length() != 6) {
         return false;
      }
      int c;
      try {
         c = Integer.parseInt(h, 16);
      } catch (NumberFormatException e) {
         return false;
      }
      float[] hsb = java.awt.Color.RGBtoHSB(c >> 16 & 0xFF, c >> 8 & 0xFF, c & 0xFF, null);
      this.hue = hsb[0];
      this.sat = hsb[1];
      this.val = hsb[2];
      this.hex = h.toUpperCase();
      this.hexBad = false;
      this.onChange.accept(String.format("#%06x", c));
      return true;
   }

   private void text(GuiGraphicsExtractor g, String s, int x, int y, int color) {
      g.text(this.font, Component.literal(s).withStyle(this.style), x, y, color, false);
   }
}
