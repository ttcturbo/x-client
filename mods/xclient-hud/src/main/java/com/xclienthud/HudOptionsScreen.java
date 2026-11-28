package com.xclienthud;

import com.mojang.blaze3d.platform.InputConstants;

import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.FontDescription;
import net.minecraft.network.chat.FontDescription.Resource;
import net.minecraft.network.chat.Style;
import net.minecraft.resources.Identifier;

/**
 * Settings page for one HUD (the gear on its tile): on/off, move on screen, size, background
 * and the HUD's own display options. Not a pause screen, so changes show live behind it.
 */
public final class HudOptionsScreen extends Screen {
   private static final int PANEL = 0xF2131317;
   private static final int LINE = 0x1CFFFFFF;
   private static final int ROW = 0x14FFFFFF;
   private static final int TEXT = 0xFFF4F4F7;
   private static final int MUTE = 0xFF8E8E9A;
   private static final int NEUTRAL = 0xFF2A2A33;
   private static final int NEUTRAL_HOVER = 0xFF363641;
   private static final int ON = 0xFF1F9E57;
   private static final int ON_HOVER = 0xFF29B866;
   private static final int OFF = 0xFFAE323A;
   private static final int OFF_HOVER = 0xFFC93D46;
   private static final int ROW_H = 30;
   private static final FontDescription MENU_FONT = new Resource(Identifier.fromNamespaceAndPath("xclienthud", "hud"));

   private final Screen parent;
   private final String id;
   private final String title;
   private final String desc;
   private final List<Click> clicks = new ArrayList<>();
   private int mx;
   private int my;

   public HudOptionsScreen(Screen parent, String id, String title, String desc) {
      super(Component.literal(title));
      this.parent = parent;
      this.id = id;
      this.title = title;
      this.desc = desc;
   }

   public boolean isPauseScreen() {
      return false;
   }

   public void extractRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick) {
      this.clicks.clear();
      this.mx = mouseX;
      this.my = mouseY;
      List<HudOptions.Option> options = HudOptions.of(this.id);
      List<HudOptions.Style> styles = HudOptions.styles(this.id);
      int w = Math.min(360, this.width - 24);
      int fullH = 104 + ROW_H * 2 + 14 + (options.isEmpty() ? 0 : 14 + options.size() * ROW_H)
         + (styles.isEmpty() ? 0 : 14 + 14 + styles.size() * ROW_H) + 12;
      int h = Math.min(fullH, this.height - 12);
      int x = (this.width - w) / 2;
      int panelY = Math.max(6, (this.height - h) / 2);
      this.maxScroll = Math.max(0, fullH - h);
      this.scrollTarget = Math.max(0, Math.min(this.maxScroll, this.scrollTarget));
      this.scroll += (this.scrollTarget - this.scroll) * 0.35F;
      if (Math.abs(this.scrollTarget - this.scroll) < 0.5F) {
         this.scroll = this.scrollTarget;
      }
      this.viewTop = panelY;
      this.viewBottom = panelY + h;
      int y = panelY - Math.round(this.scroll);

      g.fill(0, 0, this.width, this.height, 0x30000000);
      HudChrome.roundFill(g, x + 2, panelY + 4, w, h, 7, 0x60000000);
      HudChrome.roundPanel(g, x, panelY, w, h, 6, PANEL, LINE);
      g.enableScissor(x, panelY + 1, x + w, panelY + h - 1);

      boolean backHover = this.button(x + 10, y + 10, 56, 18, this::onClose);
      HudChrome.roundFill(g, x + 10, y + 10, 56, 18, 3, backHover ? NEUTRAL_HOVER : NEUTRAL);
      this.text(g, "< Back", x + 18, y + 15, TEXT);

      MenuIcons.draw(g, this.id, x + 16, y + 38, 28);
      this.text(g, this.title, x + 52, y + 42, TEXT);
      this.text(g, this.desc, x + 52, y + 54, MUTE);

      // Enabled bar, with Move on screen beside it.
      boolean on = ModMenuPrefs.on(this.id);
      int bx = x + 16;
      int by = y + 76;
      int moveW = 96;
      int bw = w - 32 - moveW - 6;
      boolean barHover = this.button(bx, by, bw, 20, () -> ModMenuPrefs.setEnabled(this.id, !ModMenuPrefs.on(this.id)));
      HudChrome.roundFill(g, bx, by, bw, 20, 3, on ? (barHover ? ON_HOVER : ON) : (barHover ? OFF_HOVER : OFF));
      this.centered(g, on ? "ENABLED" : "DISABLED", bx + bw / 2, by + 6, TEXT);
      int moveX = bx + bw + 6;
      boolean moveHover = this.button(moveX, by, moveW, 20, () -> {
         if (!ModMenuPrefs.on(this.id)) {
            ModMenuPrefs.setEnabled(this.id, true);
         }

         HudEditController.openFromMenu(this.minecraft);
      });
      HudChrome.roundFill(g, moveX, by, moveW, 20, 3, moveHover ? NEUTRAL_HOVER : NEUTRAL);
      this.centered(g, "Move on screen", moveX + moveW / 2, by + 6, TEXT);

      int row = y + 104;
      int rx = x + 16;
      int rw = w - 32;

      double size = ModMenuPrefs.doublePref(this.id + "Scale", 1.0);
      this.row(g, rx, row, rw, "Size", "Make this HUD bigger or smaller");
      this.stepper(g, rx + rw - 96, row + 5, Math.round(size * 100.0) + "%",
         () -> ModMenuPrefs.setPanelScale(this.id, Math.round((size - 0.1) * 10.0) / 10.0),
         () -> ModMenuPrefs.setPanelScale(this.id, Math.round((size + 0.1) * 10.0) / 10.0));
      row += ROW_H;

      HudPanel panel = HudPanel.byId(this.id);
      double bg = panel != null ? panel.bgOpacity() : ModMenuPrefs.panelBgOpacity(this.id, 0.72);
      this.row(g, rx, row, rw, "Background", "How see-through the box behind it is");
      this.stepper(g, rx + rw - 96, row + 5, Math.round(bg * 100.0) + "%",
         () -> ModMenuPrefs.setPanelBgOpacity(this.id, Math.round((bg - 0.1) * 10.0) / 10.0),
         () -> ModMenuPrefs.setPanelBgOpacity(this.id, Math.round((bg + 0.1) * 10.0) / 10.0));
      row += ROW_H + 14;

      if (!options.isEmpty()) {
         HudChrome.labelUpper(g, this.font, "Display", rx, row - 2);
         row += 14;
         for (HudOptions.Option o : options) {
            boolean value = HudOptions.on(this.id, o.key());
            boolean hover = this.button(rx, row, rw, ROW_H - 4, () -> {
               HudOptions.set(this.id, o.key(), !HudOptions.on(this.id, o.key()));
               ChatKeySounds.uiClick();
            });
            this.row(g, rx, row, rw, o.label(), o.desc(), hover);
            HudChrome.toggleSwitch(g, rx + rw - 46, row + 4, value);
            row += ROW_H;
         }
      }

      if (!styles.isEmpty()) {
         row += 14;
         HudChrome.labelUpper(g, this.font, "Style", rx, row - 2);
         row += 14;
         for (HudOptions.Style s : styles) {
            String current = HudOptions.style(this.id, s.key());
            if (s.isColor()) {
               this.styleRow(g, rx, row, rw, s.label(), s.desc(), 10 * 13 + 4);
               this.swatches(g, rx + rw - 10 * 13 - 4, row + 7, s, current);
            } else {
               int pillsW = this.pillsWidth(s);
               this.styleRow(g, rx, row, rw, s.label(), s.desc(), pillsW + 8);
               this.pills(g, rx + rw - pillsW - 4, row + 5, s, current);
            }
            row += ROW_H;
         }
      }

      g.disableScissor();
      if (this.maxScroll > 0) {
         // Thin scrollbar on the panel's right edge.
         int trackH = h - 12;
         int thumbH = Math.max(18, Math.round(trackH * (h / (float)fullH)));
         int thumbY = panelY + 6 + Math.round((trackH - thumbH) * (this.scroll / this.maxScroll));
         HudChrome.roundFill(g, x + w - 5, thumbY, 3, thumbH, 1, 0x50FFFFFF);
      }
   }

   private float scroll;
   private float scrollTarget;
   private int maxScroll;
   private int viewTop;
   private int viewBottom = Integer.MAX_VALUE;

   public boolean mouseScrolled(double mouseX, double mouseY, double scrollX, double scrollY) {
      if (this.maxScroll > 0) {
         this.scrollTarget = (float)Math.max(0, Math.min(this.maxScroll, this.scrollTarget - scrollY * 24.0));
         return true;
      }

      return super.mouseScrolled(mouseX, mouseY, scrollX, scrollY);
   }

   private void styleRow(GuiGraphicsExtractor g, int x, int y, int w, String label, String desc, int controlW) {
      HudChrome.roundFill(g, x, y, w, ROW_H - 4, 4, ROW);
      this.text(g, label, x + 8, y + 5, TEXT);
      this.text(g, this.fit(desc, w - 16 - controlW), x + 8, y + 15, MUTE);
   }

   /** Lunar-style color dots; the chosen one gets a ring. */
   private void swatches(GuiGraphicsExtractor g, int x, int y, HudOptions.Style s, String current) {
      for (String v : s.values()) {
         int color = HudOptions.argb(v);
         boolean hover = this.button(x, y, 11, 11, () -> {
            HudOptions.setStyle(this.id, s.key(), v);
            ChatKeySounds.uiClick();
         });
         if (v.equals(current)) {
            HudChrome.roundFill(g, x - 2, y - 2, 15, 15, 4, 0xFFF4F4F7);
            HudChrome.roundFill(g, x - 1, y - 1, 13, 13, 3, PANEL);
         } else if (hover) {
            HudChrome.roundFill(g, x - 1, y - 1, 13, 13, 3, 0x60FFFFFF);
         }
         HudChrome.roundFill(g, x, y, 11, 11, 3, color);
         if ("accent".equals(v)) {
            // Mark the accent dot so it reads as "theme color", not just another swatch (even a white accent).
            int mark = bright(color) ? 0xE0101014 : 0xE0FFFFFF;
            g.fill(x + 3, y + 5, x + 8, y + 6, mark);
            g.fill(x + 5, y + 3, x + 6, y + 8, mark);
         }
         x += 13;
      }
   }

   /** Light colors need dark text/marks on top. */
   private static boolean bright(int argb) {
      int r = argb >> 16 & 0xFF;
      int g = argb >> 8 & 0xFF;
      int b = argb & 0xFF;
      return r * 299 + g * 587 + b * 114 > 160_000;
   }

   private int pillsWidth(HudOptions.Style s) {
      int w = 0;
      for (String l : s.labels()) {
         w += this.textW(l) + 12 + 2;
      }

      return w - 2;
   }

   /** Segmented pick-one control. */
   private void pills(GuiGraphicsExtractor g, int x, int y, HudOptions.Style s, String current) {
      for (int i = 0; i < s.values().size(); i++) {
         String v = s.values().get(i);
         String l = s.labels().get(i);
         int pw = this.textW(l) + 12;
         boolean on = v.equals(current);
         boolean hover = this.button(x, y, pw, 16, () -> {
            HudOptions.setStyle(this.id, s.key(), v);
            ChatKeySounds.uiClick();
         });
         int fill = HudChrome.accentFill(0.85F);
         HudChrome.roundFill(g, x, y, pw, 16, 3, on ? fill : (hover ? NEUTRAL_HOVER : NEUTRAL));
         this.centered(g, l, x + pw / 2, y + 4, on ? (bright(fill) ? 0xFF101014 : 0xFFFFFFFF) : MUTE);
         x += pw + 2;
      }
   }

   private void row(GuiGraphicsExtractor g, int x, int y, int w, String label, String desc) {
      this.row(g, x, y, w, label, desc, false);
   }

   private void row(GuiGraphicsExtractor g, int x, int y, int w, String label, String desc, boolean hover) {
      HudChrome.roundFill(g, x, y, w, ROW_H - 4, 4, hover ? 0x22FFFFFF : ROW);
      this.text(g, label, x + 8, y + 5, TEXT);
      this.text(g, this.fit(desc, w - 120), x + 8, y + 15, MUTE);
   }

   private void stepper(GuiGraphicsExtractor g, int x, int y, String value, Runnable minus, Runnable plus) {
      boolean mh = this.button(x, y, 18, 16, minus);
      HudChrome.roundFill(g, x, y, 18, 16, 3, mh ? NEUTRAL_HOVER : NEUTRAL);
      this.centered(g, "-", x + 9, y + 4, TEXT);
      this.centered(g, value, x + 48, y + 4, TEXT);
      boolean ph = this.button(x + 78, y, 18, 16, plus);
      HudChrome.roundFill(g, x + 78, y, 18, 16, 3, ph ? NEUTRAL_HOVER : NEUTRAL);
      this.centered(g, "+", x + 87, y + 4, TEXT);
   }

   /** Registers a click area; returns whether the mouse is over it. */
   private boolean button(int x, int y, int w, int h, Runnable action) {
      // Clip click areas to the visible (scrolled) part of the panel.
      int y0 = Math.max(y, this.viewTop);
      int y1 = Math.min(y + h, this.viewBottom);
      if (y1 <= y0) {
         return false;
      }

      this.clicks.add(new Click(x, y0, x + w, y1, action));
      return this.mx >= x && this.my >= y0 && this.mx < x + w && this.my < y1;
   }

   public boolean mouseClicked(MouseButtonEvent event, boolean doubleClick) {
      if (event.button() == InputConstants.MOUSE_BUTTON_LEFT) {
         // Last registered wins, so a stepper inside a row beats the row.
         for (int i = this.clicks.size() - 1; i >= 0; i--) {
            Click c = this.clicks.get(i);
            if (event.x() >= c.x0 && event.y() >= c.y0 && event.x() < c.x1 && event.y() < c.y1) {
               c.action.run();
               return true;
            }
         }
      }

      return super.mouseClicked(event, doubleClick);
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

   private Component styled(String s) {
      return Component.literal(s).withStyle(Style.EMPTY.withFont(MENU_FONT));
   }

   private void text(GuiGraphicsExtractor g, String s, int x, int y, int color) {
      g.text(this.font, this.styled(s), x, y, color, false);
   }

   private void centered(GuiGraphicsExtractor g, String s, int cx, int y, int color) {
      this.text(g, s, cx - this.textW(s) / 2, y, color);
   }

   private int textW(String s) {
      return this.font.width(this.styled(s));
   }

   private String fit(String s, int max) {
      if (this.textW(s) <= max) {
         return s;
      }

      String out = s;
      while (!out.isEmpty() && this.textW(out + "..") > max) {
         out = out.substring(0, out.length() - 1);
      }

      return out + "..";
   }

   private record Click(int x0, int y0, int x1, int y1, Runnable action) {
   }
}
