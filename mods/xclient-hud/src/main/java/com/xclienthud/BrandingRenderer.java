package com.xclienthud;

import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.renderer.RenderPipelines;
import net.minecraft.resources.Identifier;
import net.minecraft.util.Mth;

public final class BrandingRenderer {
   public static final Identifier LOGO = Identifier.fromNamespaceAndPath("xclienthud", "textures/gui/logo.png");

   private BrandingRenderer() {
   }

   public static void drawLogo(GuiGraphicsExtractor g, int x, int y, int size) {
      drawLogo(g, x, y, size, ModMenuPrefs.accentArgb());
   }

   public static void drawLogo(GuiGraphicsExtractor g, int x, int y, int size, int color) {
      try {
         g.blit(RenderPipelines.GUI_TEXTURED, LOGO, x, y, 0.0F, 0.0F, size, size, size, size, color);
      } catch (Throwable ignored) {
         HudChrome.circle(g, x, y, size, color);
      }
   }

   public static void drawInventoryFooter(GuiGraphicsExtractor g, Font font, int guiW, int guiH) {
      String label = "X Client";
      int logo = 14;
      int gap = 6;
      int tw = font.width(label);
      int totalW = logo + gap + tw;
      int x = guiW - totalW - 10;
      int y = guiH - logo - 8;
      drawLogo(g, x, y, logo);
      g.text(font, label, x + logo + gap, y + Math.max(0, (logo - 9) / 2) + 1, -1185282, false);
   }

   private static final String SPLASH_TITLE = "X Client";
   /** 7-row pixel glyphs (rows top to bottom, '#' = lit) for the letters the splash needs. */
   private static final java.util.Map<Character, String[]> PIXEL_GLYPHS = java.util.Map.of(
      'X', new String[]{"#...#", "#...#", ".#.#.", "..#..", ".#.#.", "#...#", "#...#"},
      'C', new String[]{".###.", "#...#", "#....", "#....", "#....", "#...#", ".###."},
      'l', new String[]{"##.", ".#.", ".#.", ".#.", ".#.", ".#.", "###"},
      'i', new String[]{".#.", "...", "##.", ".#.", ".#.", ".#.", "###"},
      'e', new String[]{".....", ".....", ".###.", "#...#", "#####", "#....", ".####"},
      'n', new String[]{".....", ".....", "####.", "#...#", "#...#", "#...#", "#...#"},
      't', new String[]{"..#..", "..#..", "#####", "..#..", "..#..", "..#..", "...##"}
   );

   private static int pixelWidth(String text, int scale) {
      int w = 0;
      for (int i = 0; i < text.length(); i++) {
         String[] glyph = PIXEL_GLYPHS.get(text.charAt(i));
         w += ((glyph == null ? 3 : glyph[0].length()) + 1) * scale;
      }
      return Math.max(0, w - scale);
   }

   private static void drawPixelText(GuiGraphicsExtractor g, String text, int x, int y, int scale, int argb) {
      for (int i = 0; i < text.length(); i++) {
         String[] glyph = PIXEL_GLYPHS.get(text.charAt(i));
         if (glyph == null) {
            x += 4 * scale;
            continue;
         }
         for (int row = 0; row < glyph.length; row++) {
            String r = glyph[row];
            int col = 0;
            while (col < r.length()) {
               if (r.charAt(col) != '#') {
                  col++;
                  continue;
               }
               int start = col;
               while (col < r.length() && r.charAt(col) == '#') {
                  col++;
               }
               g.fill(x + start * scale, y + row * scale, x + col * scale, y + (row + 1) * scale, argb);
            }
         }
         x += (glyph[0].length() + 1) * scale;
      }
   }

   public static float drawLoadingSplash(GuiGraphicsExtractor g, Font font, int guiW, int guiH, float progress, float fadeAlpha) {
      float a = Mth.clamp(fadeAlpha, 0.0F, 1.0F);
      int bg = HudChrome.withAlpha(526350, a);
      g.nextStratum();
      g.fill(0, 0, guiW, guiH, bg);
      g.fill(0, guiH / 3, guiW, guiH * 2 / 3, HudChrome.withAlpha(ModMenuPrefs.accentArgb(), a * 0.12F));
      int logo = Math.min(96, Math.max(48, guiW / 8));
      int cx = guiW / 2;
      int cy = guiH / 2 - 24;
      int lx = cx - logo / 2;
      int ly = cy - logo / 2 - 12;
      drawLogo(g, lx, ly, logo, HudChrome.withAlpha(ModMenuPrefs.accentArgb(), a));
      // Not font-drawn: the splash shows while the resource reload rebuilds fonts, and text drawn with the
      // half-loaded font comes out as missing-glyph boxes.
      int scale = guiW >= 480 ? 2 : 1;
      int tw = pixelWidth(SPLASH_TITLE, scale);
      drawPixelText(g, SPLASH_TITLE, cx - tw / 2, ly + logo + 8, scale, HudChrome.withAlpha(16052983, a));
      int barW = Math.min(220, guiW / 2);
      int barH = 4;
      int bx = cx - barW / 2;
      int by = ly + logo + 32;
      float p = Mth.clamp(progress, 0.0F, 1.0F);
      g.fill(bx, by, bx + barW, by + barH, HudChrome.withAlpha(16777215, a * 0.18F));
      g.fill(bx, by, bx + Math.round(barW * p), by + barH, HudChrome.withAlpha(ModMenuPrefs.accentArgb(), a));
      return a;
   }

   public static void drawCornerBrand(GuiGraphicsExtractor g, Font font, int guiW, int guiH) {
      String label = "X Client";
      int logo = 16;
      int gap = 6;
      int tw = font.width(label);
      int x = guiW - (logo + gap + tw) - 12;
      int y = guiH - logo - 12;
      drawLogo(g, x, y, logo);
      g.text(font, label, x + logo + gap, y + Math.max(0, (logo - 9) / 2) + 1, -1185282, false);
   }
}
