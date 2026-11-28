package com.xclienthud;

import com.mojang.blaze3d.platform.InputConstants;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.FontDescription.Resource;
import net.minecraft.network.chat.Style;
import net.minecraft.resources.Identifier;

/** Stretched Resolution: pick the ratio the world is stretched from. */
public final class StretchSettingsScreen extends Screen {
   static final String[] RATIOS = {"4:3", "5:4", "16:10", "3:2"};
   private static final int W = 300;
   private static final int TEXT = 0xFFF2F2F5;
   private static final int MUTE = 0xFF9A9AA6;
   private static final Style FONT = Style.EMPTY.withFont(new Resource(Identifier.fromNamespaceAndPath("xclienthud", "menu")));
   private static final Style TITLE = Style.EMPTY.withFont(new Resource(Identifier.fromNamespaceAndPath("xclienthud", "menu_title")));

   private final Screen parent;
   private final List<Hit> hits = new ArrayList<>();
   private int mx;
   private int my;
   private int trackX;
   private int trackY;
   private int trackW;
   private boolean dragging;

   public StretchSettingsScreen(Screen parent) {
      super(Component.literal("Stretched Resolution"));
      this.parent = parent;
   }

   public boolean isPauseScreen() {
      return false;
   }

   public void extractRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick) {
      this.extractTransparentBackground(g);
      this.hits.clear();
      this.mx = mouseX;
      this.my = mouseY;
      g.fill(0, 0, this.width, this.height, 0x55000000);
      int h = 196;
      int x = (this.width - W) / 2;
      int y = (this.height - h) / 2;
      HudChrome.smoothBox(g, x - 2, y + 4, W + 4, h + 4, 14.0F, 0.0F, 0x66000000, 0);
      HudChrome.smoothBox(g, x, y, W, h, 12.0F, 0.5F, 0xF2101014, 0x1FFFFFFF);
      MenuIcons.draw(g, "stretched_res", x + 16, y + 14, 18);
      g.text(this.font, Component.literal("Stretched Resolution").withStyle(TITLE), x + 42, y + 19, TEXT, false);
      this.text(g, "Lower ratio stretches the world wider", x + 16, y + 40, MUTE);

      // Slider: any ratio from 1.00 to 1.77.
      float value = ModuleController.stretchValue();
      String preset = presetFor(value);
      this.text(g, "Ratio", x + 16, y + 64, 0xFFC4C4CE);
      String shown = String.format(java.util.Locale.ROOT, "%.2f", value) + (preset != null ? "  (" + preset + ")" : "");
      this.text(g, shown, x + W - 16 - this.width(shown), y + 64, TEXT);
      this.trackX = x + 16;
      this.trackW = W - 32;
      this.trackY = y + 84;
      float f = (value - ModuleController.STRETCH_MIN) / (ModuleController.STRETCH_MAX - ModuleController.STRETCH_MIN);
      int fillW = Math.max(4, Math.round(this.trackW * f));
      HudChrome.smoothBox(g, this.trackX, this.trackY, this.trackW, 4, 2.0F, 0.0F, 0x30FFFFFF, 0);
      HudChrome.smoothBox(g, this.trackX, this.trackY, fillW, 4, 2.0F, 0.0F, HudChrome.accentFill(0.95F), 0);
      // Small ticks where the presets sit, so you can find them while dragging.
      for (String r : RATIOS) {
         float pf = (ratioOf(r) - ModuleController.STRETCH_MIN) / (ModuleController.STRETCH_MAX - ModuleController.STRETCH_MIN);
         int tx = this.trackX + Math.round(this.trackW * pf);
         g.fill(tx, this.trackY + 7, tx + 1, this.trackY + 10, 0x66FFFFFF);
      }
      boolean sliderHot = this.dragging || this.hot(this.trackX - 4, this.trackY - 8, this.trackW + 8, 20);
      int knob = sliderHot ? 12 : 10;
      HudChrome.smoothBox(g, this.trackX + fillW - knob / 2, this.trackY + 2 - knob / 2, knob, knob, knob / 2.0F, 0.0F, 0xFFFFFFFF, 0);

      // Presets
      this.text(g, "Presets", x + 16, y + 106, MUTE);
      int pw = (W - 32 - 3 * 8) / 4;
      for (int i = 0; i < RATIOS.length; i++) {
         String r = RATIOS[i];
         int px = x + 16 + i * (pw + 8);
         int py = y + 120;
         boolean on = r.equals(preset);
         boolean hover = this.hot(px, py, pw, 28);
         HudChrome.smoothBox(g, px, py, pw, 28, 8.0F, on ? 1.0F : 0.5F, on ? HudChrome.accentFill(0.16F) : (hover ? 0x24FFFFFF : 0x12FFFFFF),
            on ? HudChrome.accentBright(1.0F) : 0x14FFFFFF);
         this.centered(g, r, px + pw / 2, py + 10, on ? TEXT : 0xFFC4C4CE);
         this.hits.add(new Hit(px, py, pw, 28, () -> this.set(r)));
      }

      int bw = 90;
      int bx = x + W - 16 - bw;
      int by = y + h - 34;
      boolean hover = this.hot(bx, by, bw, 22);
      HudChrome.smoothBox(g, bx, by, bw, 22, 7.0F, 0.0F, HudChrome.accentFill(hover ? 1.0F : 0.85F), 0);
      this.centered(g, "Done", bx + bw / 2, by + 8, onAccent());
      this.hits.add(new Hit(bx, by, bw, 22, this::onClose));
   }

   /** Saves a ratio and turns the module on, so the change shows straight away. */
   private void set(String ratio) {
      ModuleController.setStretch(ratio);
      if (!ModMenuPrefs.on("stretched_res")) {
         ModMenuPrefs.setEnabled("stretched_res", true);
      }
   }

   private static float ratioOf(String preset) {
      String[] p = preset.split(":");
      return Float.parseFloat(p[0]) / Float.parseFloat(p[1]);
   }

   /** The preset this ratio matches, or null for a custom slider value. */
   private static String presetFor(float value) {
      for (String r : RATIOS) {
         if (Math.abs(ratioOf(r) - value) < 0.005F) {
            return r;
         }
      }
      return null;
   }

   /** Snaps to a preset when you let go close to one, otherwise keeps two decimals. */
   private void dragTo(double px) {
      float f = (float)Math.max(0.0, Math.min(1.0, (px - this.trackX) / this.trackW));
      float v = ModuleController.STRETCH_MIN + f * (ModuleController.STRETCH_MAX - ModuleController.STRETCH_MIN);
      for (String r : RATIOS) {
         if (Math.abs(ratioOf(r) - v) < 0.012F) {
            if (!r.equals(ModuleController.stretchName())) {
               this.set(r);
            }
            return;
         }
      }
      String next = String.format(java.util.Locale.ROOT, "%.2f", v);
      if (!next.equals(ModuleController.stretchName())) {
         this.set(next);
      }
   }

   private int width(String s) {
      return this.font.width(Component.literal(s).withStyle(FONT));
   }

   private static int onAccent() {
      int a = ModMenuPrefs.accentArgb();
      float l = ((a >> 16 & 0xFF) * 0.299F + (a >> 8 & 0xFF) * 0.587F + (a & 0xFF) * 0.114F) / 255.0F;
      return l > 0.6F ? 0xFF101014 : 0xFFFFFFFF;
   }

   private boolean hot(int x, int y, int w, int h) {
      return this.mx >= x && this.my >= y && this.mx < x + w && this.my < y + h;
   }

   private void text(GuiGraphicsExtractor g, String s, int x, int y, int color) {
      g.text(this.font, Component.literal(s).withStyle(FONT), x, y, color, false);
   }

   private void centered(GuiGraphicsExtractor g, String s, int cx, int y, int color) {
      this.text(g, s, cx - this.font.width(Component.literal(s).withStyle(FONT)) / 2, y, color);
   }

   public boolean mouseClicked(MouseButtonEvent event, boolean doubleClick) {
      if (event.button() == InputConstants.MOUSE_BUTTON_LEFT) {
         if (event.x() >= this.trackX - 4 && event.x() < this.trackX + this.trackW + 4 && event.y() >= this.trackY - 8 && event.y() < this.trackY + 12) {
            this.dragging = true;
            this.dragTo(event.x());
            return true;
         }
         for (Hit h : this.hits) {
            if (event.x() >= h.x && event.y() >= h.y && event.x() < h.x + h.w && event.y() < h.y + h.h) {
               ChatKeySounds.uiClick();
               h.action.run();
               return true;
            }
         }
      }
      return true;
   }

   public boolean mouseDragged(MouseButtonEvent event, double dx, double dy) {
      if (this.dragging) {
         this.dragTo(event.x());
         return true;
      }
      return super.mouseDragged(event, dx, dy);
   }

   public boolean mouseReleased(MouseButtonEvent event) {
      this.dragging = false;
      return super.mouseReleased(event);
   }

   public boolean keyPressed(KeyEvent event) {
      if (event.key() == InputConstants.KEY_ESCAPE) {
         this.onClose();
         return true;
      }
      return super.keyPressed(event);
   }

   public void onClose() {
      if (this.minecraft != null) {
         this.minecraft.gui.setScreen(this.parent);
      }
   }

   private record Hit(int x, int y, int w, int h, Runnable action) {
   }
}
