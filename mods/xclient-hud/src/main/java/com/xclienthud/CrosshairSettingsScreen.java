package com.xclienthud;

import com.mojang.blaze3d.platform.InputConstants;

import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.FontDescription.Resource;
import net.minecraft.network.chat.Style;
import net.minecraft.resources.Identifier;
import org.joml.Matrix3x2fStack;

/**
 * Crosshair editor: every option visible at once (no click-to-cycle), shapes and colors picked
 * by sight, sliders you can drag, and a live preview you can check against light and dark
 * backgrounds before going back in game.
 */
public final class CrosshairSettingsScreen extends Screen {
   private static final int CARD_W = 540;
   private static final int CARD_H = 336;
   private static final int PAD = 14;
   private static final int LEFT_W = 312;

   private static final String[] STYLES = {"cross", "crossdot", "tshape", "xcross", "dot", "circle", "box", "arrow"};
   private static final String[] STYLE_NAMES = {"Classic", "Cross+", "T", "X", "Dot", "Circle", "Box", "Arrow"};
   private static final String[] COLORS = {"accent", "#ffffff", "#22d3ee", "#22c55e", "#facc15", "#f97316", "#f43f5e", "#a855f7", "#000000"};
   private static final String[] COLOR_NAMES = {"Accent", "White", "Cyan", "Green", "Yellow", "Orange", "Red", "Purple", "Black"};
   /** Preview backdrops: check the crosshair stays visible on sky, grass, stone, night and snow. */
   private static final String[] OUTLINE_COLORS = {"#000000", "#ffffff", "#1e1b4b", "accent"};
   private static final String[] OUTLINE_NAMES = {"Black", "White", "Navy", "Accent"};
   /** Quick starting points: name, style, size, gap, thickness, outline, dot. */
   private static final Object[][] PRESETS = {
      {"Classic", "cross", 16, 4, 2, true, false},
      {"Tiny dot", "dot", 6, 0, 2, true, false},
      {"Pro", "cross", 10, 4, 1, true, true},
      {"Ring", "circle", 14, 0, 1, false, true}
   };
   private static final int[] BACKDROPS = {0xFF7DA7F5, 0xFF5E9C3A, 0xFF7A7A7A, 0xFF0B0E1C, 0xFFF2F5F8};
   private static final String[] BACKDROP_NAMES = {"Sky", "Grass", "Stone", "Night", "Snow"};

   private static final int CARD = 0xF2101014;
   private static final int CARD_EDGE = 0x24FFFFFF;
   private static final int TILE = 0x12FFFFFF;
   private static final int TILE_HOVER = 0x24FFFFFF;
   private static final int EDGE = 0x14FFFFFF;
   private static final int TEXT = 0xFFF4F4F7;
   private static final int SOFT = 0xFFC4C4CE;
   private static final int MUTE = 0xFF8A8A96;
   /** Same smooth fonts as the Right Shift menu. */
   private static final Style FONT = Style.EMPTY.withFont(new Resource(Identifier.fromNamespaceAndPath("xclienthud", "menu")));
   private static final Style TITLE = Style.EMPTY.withFont(new Resource(Identifier.fromNamespaceAndPath("xclienthud", "menu_title")));

   private static int backdrop = 1;

   private final Screen parent;
   private final List<Click> clicks = new ArrayList<>();
   private final List<Slider> sliders = new ArrayList<>();
   private Slider dragging;
   private ColorWheelPopup picker;
   private int cardX;
   private int cardY;
   private float ui = 1.0F;
   private int mx;
   private int my;

   public CrosshairSettingsScreen(Screen parent) {
      super(Component.literal("Crosshair"));
      this.parent = parent;
   }

   public boolean isPauseScreen() {
      return false;
   }

   public void extractRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick) {
      this.extractTransparentBackground(g);
      this.clicks.clear();
      this.sliders.clear();
      g.fill(0, 0, this.width, this.height, 0x66000000);
      this.ui = Math.min(1.0F, Math.min((this.width - 16) / (float)CARD_W, (this.height - 16) / (float)CARD_H));
      this.mx = (int)Math.floor(mouseX / this.ui);
      this.my = (int)Math.floor(mouseY / this.ui);
      int x = Math.round((this.width / this.ui - CARD_W) / 2.0F);
      int y = Math.round((this.height / this.ui - CARD_H) / 2.0F);
      this.cardX = x;
      this.cardY = y;
      int realMx = this.mx;
      int realMy = this.my;
      if (this.picker != null) {
         // Nothing behind the color picker reacts to the mouse.
         this.mx = -10000;
         this.my = -10000;
      }
      Matrix3x2fStack pose = g.pose();
      pose.pushMatrix();
      pose.scale(this.ui, this.ui);

      HudChrome.smoothBox(g, x - 2, y + 4, CARD_W + 4, CARD_H + 4, 14.0F, 0.0F, 0x66000000, 0);
      HudChrome.smoothBox(g, x, y, CARD_W, CARD_H, 12.0F, 0.5F, CARD, 0x1FFFFFFF);

      // header
      int left = x + PAD;
      int top = y + PAD;
      MenuIcons.draw(g, "crosshair", left, top - 1, 16);
      g.text(this.font, Component.literal("Crosshair").withStyle(TITLE), left + 22, top + 3, TEXT, false);
      boolean on = ModMenuPrefs.on("crosshair");
      String state = on ? "Custom crosshair on" : "Vanilla crosshair";
      int swx = x + CARD_W - PAD - 38;
      this.text(g, state, swx - 8 - this.textW(state), top + 4, on ? SOFT : MUTE);
      this.click(swx, top - 2, 38, 20, () -> ModMenuPrefs.setEnabled("crosshair", !ModMenuPrefs.on("crosshair")));
      HudChrome.toggleSwitch(g, swx, top - 2, on);
      int row = top + 26;
      g.fill(left, row - 6, x + CARD_W - PAD, row - 5, EDGE);

      // left column: shape, color, sizes, switches
      this.label(g, "Shape", left, row);
      int tile = 34;
      int tileGap = (LEFT_W - tile * STYLES.length) / (STYLES.length - 1);
      for (int i = 0; i < STYLES.length; i++) {
         String s = STYLES[i];
         int tx = left + i * (tile + tileGap);
         int ty = row + 12;
         boolean picked = s.equals(ModMenuPrefs.crosshairStyle());
         boolean hover = this.click(tx, ty, tile, tile, () -> this.change(() -> ModMenuPrefs.setCrosshairStyle(s)));
         HudChrome.smoothBox(g, tx, ty, tile, tile, 6.0F, picked ? 1.0F : 0.5F, hover ? TILE_HOVER : TILE, picked ? HudChrome.accentBright(1.0F) : EDGE);
         // Small, fixed-size sample so every shape fits its tile.
         CrosshairRenderer.drawAt(g, tx + tile / 2, ty + tile / 2 - 4, s, 13, s.equals("circle") ? 8 : 4, 1, picked ? HudChrome.accentBright(1.0F) : SOFT, false, false);
         this.centeredSmall(g, STYLE_NAMES[i], tx + tile / 2, ty + tile - 9, picked ? TEXT : MUTE);
      }

      row += 12 + tile + 10;
      this.label(g, "Color", left, row);
      String color = ModMenuPrefs.crosshairColor();
      for (int i = 0; i < COLORS.length; i++) {
         String c = COLORS[i];
         int sx = left + i * 22;
         int sy = row + 12;
         boolean picked = c.equalsIgnoreCase(color);
         boolean hover = this.click(sx, sy, 18, 18, () -> this.pickColor(c));
         if (picked || hover) {
            HudChrome.smoothBox(g, sx - 2, sy - 2, 22, 22, 11.0F, 0.0F, picked ? HudChrome.accentBright(1.0F) : 0x66FFFFFF, 0);
         }

         HudChrome.smoothBox(g, sx, sy, 18, 18, 9.0F, 0.5F, 0xFF000000 | ModMenuPrefs.resolveColor(c), 0x55FFFFFF);
         if (i == 0) {
            // Accent can be white too, so mark it.
            int ac = ModMenuPrefs.resolveColor(c);
            this.centered(g, "A", sx + 9, sy + 5, lum(ac) > 0.6F ? 0xFF101014 : TEXT);
         }
         if (hover) {
            this.hint(COLOR_NAMES[i]);
         }
      }

      // Custom: the color wheel with a hex code.
      {
         int sx = left + COLORS.length * 22;
         int sy = row + 12;
         boolean custom = color.startsWith("#") && java.util.Arrays.stream(COLORS).noneMatch(c -> c.equalsIgnoreCase(color));
         boolean hover = this.click(sx, sy, 18, 18, () -> this.openPicker("Crosshair color", ModMenuPrefs.resolveColor(ModMenuPrefs.crosshairColor()),
            this::pickColor));
         if (custom || hover) {
            HudChrome.smoothBox(g, sx - 2, sy - 2, 22, 22, 11.0F, 0.0F, custom ? HudChrome.accentBright(1.0F) : 0x66FFFFFF, 0);
         }
         ColorWheelPopup.swatch(g, sx, sy, 18);
         if (hover) {
            this.hint("Custom color: wheel + hex code");
         }
      }

      // The color in use: swatch + hex code. Click it for the color wheel.
      {
         int cx0 = left + (COLORS.length + 1) * 22 + 6;
         int cy0 = row + 11;
         String hex = String.format("#%06X", ModMenuPrefs.resolveColor(color) & 0xFFFFFF);
         int cw = LEFT_W - (cx0 - left);
         boolean hover = this.click(cx0, cy0, cw, 20, () -> this.openPicker("Crosshair color", ModMenuPrefs.resolveColor(ModMenuPrefs.crosshairColor()),
            this::pickColor));
         HudChrome.smoothBox(g, cx0, cy0, cw, 20, 6.0F, 0.5F, hover ? TILE_HOVER : TILE, EDGE);
         HudChrome.smoothBox(g, cx0 + 4, cy0 + 4, 12, 12, 4.0F, 0.5F, 0xFF000000 | ModMenuPrefs.resolveColor(color), 0x55FFFFFF);
         this.text(g, hex, cx0 + 21, cy0 + 7, TEXT);
         if (hover) {
            this.hint("Pick any color: wheel + hex code");
         }
      }

      row += 12 + 18 + 10;
      this.slider(g, "Size", ModMenuPrefs.crosshairSize(), 0, 48, left, row, ModMenuPrefs::setCrosshairSize);
      row += 24;
      boolean gapUsed = !"dot".equals(ModMenuPrefs.crosshairStyle()) && !"circle".equals(ModMenuPrefs.crosshairStyle());
      this.slider(g, gapUsed ? "Gap" : "Gap (n/a)", ModMenuPrefs.crosshairGap(), 0, 24, left, row, ModMenuPrefs::setCrosshairGap);
      row += 24;
      this.slider(g, "Thickness", ModMenuPrefs.crosshairThickness(), 0, 8, left, row, ModMenuPrefs::setCrosshairThickness);
      row += 24;
      this.slider(g, "Opacity %", ModMenuPrefs.crosshairOpacity(), 10, 100, left, row, ModMenuPrefs::setCrosshairOpacity);
      row += 26;

      int colW = (LEFT_W - 10) / 2;
      this.toggle(g, "Outline", ModMenuPrefs.crosshairOutline(), left, row, colW, () -> ModMenuPrefs.setCrosshairOutline(!ModMenuPrefs.crosshairOutline()));
      this.toggle(g, "Center dot", ModMenuPrefs.crosshairDot(), left + colW + 10, row, colW, () -> ModMenuPrefs.setCrosshairDot(!ModMenuPrefs.crosshairDot()));
      row += 23;
      this.toggle(g, "Target color", ModMenuPrefs.crosshairDynamic(), left, row, colW, () -> ModMenuPrefs.setCrosshairDynamic(!ModMenuPrefs.crosshairDynamic()));
      this.toggle(g, "Show in F5", ModMenuPrefs.crosshairShowInF5(), left + colW + 10, row, colW, () -> ModMenuPrefs.setCrosshairShowInF5(!ModMenuPrefs.crosshairShowInF5()));
      row += 23;
      boolean invert = ModMenuPrefs.opt("crosshair_invert", false);
      boolean cooldown = ModMenuPrefs.opt("crosshair_cooldown", false);
      if (this.toggle(g, "Invert (vanilla)", invert, left, row, colW, () -> ModMenuPrefs.setOpt("crosshair_invert", !invert))) {
         this.hint(invert ? "Picking a color turns this off" : "Inverts what's behind it, like vanilla");
      }
      if (this.toggle(g, "Cooldown bar", cooldown, left + colW + 10, row, colW, () -> ModMenuPrefs.setOpt("crosshair_cooldown", !cooldown))) {
         this.hint("Attack cooldown under the crosshair");
      }
      row += 26;
      this.text(g, "Outline color", left, row + 4, SOFT);
      String oc = ModMenuPrefs.crosshairOutlineColor();
      for (int i = 0; i < OUTLINE_COLORS.length; i++) {
         String c = OUTLINE_COLORS[i];
         int sx = left + 96 + i * 22;
         boolean picked = c.equalsIgnoreCase(oc);
         boolean hover = this.click(sx, row, 16, 16, () -> this.change(() -> ModMenuPrefs.setCrosshairOutlineColor(c)));
         if (picked || hover) {
            HudChrome.smoothBox(g, sx - 2, row - 2, 20, 20, 10.0F, 0.0F, picked ? HudChrome.accentBright(1.0F) : 0x66FFFFFF, 0);
         }
         HudChrome.smoothBox(g, sx, row, 16, 16, 8.0F, 0.5F, 0xFF000000 | ModMenuPrefs.resolveColor(c), 0x55FFFFFF);
         if (hover) {
            this.hint(OUTLINE_NAMES[i] + " outline");
         }
      }
      {
         int sx = left + 96 + OUTLINE_COLORS.length * 22;
         int oy = row;
         boolean custom = oc.startsWith("#") && java.util.Arrays.stream(OUTLINE_COLORS).noneMatch(c -> c.equalsIgnoreCase(oc));
         boolean hover = this.click(sx, oy, 16, 16, () -> this.openPicker("Outline color", ModMenuPrefs.resolveColor(ModMenuPrefs.crosshairOutlineColor()),
            c -> this.change(() -> ModMenuPrefs.setCrosshairOutlineColor(c))));
         if (custom || hover) {
            HudChrome.smoothBox(g, sx - 2, oy - 2, 20, 20, 10.0F, 0.0F, custom ? HudChrome.accentBright(1.0F) : 0x66FFFFFF, 0);
         }
         ColorWheelPopup.swatch(g, sx, oy, 16);
         if (hover) {
            this.hint("Custom outline: wheel + hex code");
         }
      }

      // right column: preview
      int px = left + LEFT_W + 16;
      int pw = x + CARD_W - PAD - px;
      int pyTop = top + 26;
      this.label(g, "Preview (real size)", px, pyTop);
      int stage = pyTop + 12;
      int ph = 118;
      HudChrome.smoothBox(g, px, stage, pw, ph, 8.0F, 0.5F, 0xFF000000 | BACKDROPS[backdrop], EDGE);
      CrosshairRenderer.drawAt(g, px + pw / 2, stage + ph / 2);
      int chipY = stage + ph + 8;
      int chipW = (pw - 4 * 4) / 5;
      for (int i = 0; i < BACKDROPS.length; i++) {
         int cx = px + i * (chipW + 4);
         int idx = i;
         boolean picked = i == backdrop;
         boolean hover = this.click(cx, chipY, chipW, 14, () -> backdrop = idx);
         HudChrome.smoothBox(g, cx, chipY, chipW, 14, 4.0F, picked ? 1.0F : 0.5F, 0xFF000000 | BACKDROPS[i], picked ? HudChrome.accentBright(1.0F) : (hover ? 0x66FFFFFF : EDGE));
         if (hover) {
            this.hint(BACKDROP_NAMES[i] + " background");
         }
      }

      int presetY = chipY + 34;
      this.label(g, "Presets", px, presetY);
      int presetW = (pw - 6) / 2;
      for (int i = 0; i < PRESETS.length; i++) {
         Object[] p = PRESETS[i];
         int bx = px + (i % 2) * (presetW + 6);
         int bY = presetY + 12 + (i / 2) * 26;
         boolean hover = this.click(bx, bY, presetW, 22, () -> this.change(() -> {
            ModMenuPrefs.setCrosshairStyle((String)p[1]);
            ModMenuPrefs.setCrosshairSize((Integer)p[2]);
            ModMenuPrefs.setCrosshairGap((Integer)p[3]);
            ModMenuPrefs.setCrosshairThickness((Integer)p[4]);
            ModMenuPrefs.setCrosshairOutline((Boolean)p[5]);
            ModMenuPrefs.setCrosshairDot((Boolean)p[6]);
         }));
         HudChrome.smoothBox(g, bx, bY, presetW, 22, 6.0F, 0.5F, hover ? TILE_HOVER : TILE, EDGE);
         CrosshairRenderer.drawAt(g, bx + 13, bY + 11, (String)p[1], Math.min(13, (Integer)p[2]), (Integer)p[3], 1, SOFT, false, (Boolean)p[6]);
         this.text(g, (String)p[0], bx + 26, bY + 7, hover ? TEXT : SOFT);
      }

      int by = y + CARD_H - PAD - 22;
      int bw = (pw - 6) / 2;
      this.button(g, "Reset", px, by, bw, false, this::reset);
      this.button(g, "Done", px + bw + 6, by, pw - bw - 6, true, this::goBack);
      if (this.hintText != null) {
         this.centeredSmall(g, this.hintText, px + pw / 2, chipY + 20, SOFT);
      }

      this.hintText = null;
      this.mx = realMx;
      this.my = realMy;
      if (this.picker != null) {
         this.picker.render(g, this.mx, this.my);
      }
      pose.popMatrix();
   }

   private void openPicker(String title, int rgb, java.util.function.Consumer<String> set) {
      this.picker = new ColorWheelPopup(title, rgb, this.font, FONT, set);
      this.picker.place(this.cardX + (CARD_W - ColorWheelPopup.W) / 2, this.cardY + (CARD_H - ColorWheelPopup.H) / 2, this.cardX, this.cardY, CARD_W, CARD_H);
   }

   private String hintText;

   private void hint(String text) {
      this.hintText = text;
   }

   private void label(GuiGraphicsExtractor g, String s, int x, int y) {
      this.text(g, s, x, y, MUTE);
   }

   private void slider(GuiGraphicsExtractor g, String name, int value, int min, int max, int x, int y, java.util.function.IntConsumer set) {
      this.text(g, name, x, y + 5, SOFT);
      String v = value + "";
      int minusX = x + 96;
      int trackX = minusX + 20;
      int trackW = LEFT_W - 96 - 20 - 20 - 26;
      int plusX = trackX + trackW + 4;
      boolean mh = this.click(minusX, y, 16, 16, () -> this.change(() -> set.accept(value - 1)));
      boolean ph = this.click(plusX, y, 16, 16, () -> this.change(() -> set.accept(value + 1)));
      HudChrome.smoothBox(g, minusX, y, 16, 16, 4.0F, 0.5F, mh ? TILE_HOVER : TILE, EDGE);
      HudChrome.smoothBox(g, plusX, y, 16, 16, 4.0F, 0.5F, ph ? TILE_HOVER : TILE, EDGE);
      this.centered(g, "-", minusX + 8, y + 4, TEXT);
      this.centered(g, "+", plusX + 8, y + 4, TEXT);
      float f = (value - min) / (float)(max - min);
      int ty = y + 6;
      HudChrome.smoothBox(g, trackX, ty, trackW, 4, 2.0F, 0.0F, 0x30FFFFFF, 0);
      int fillW = Math.max(4, Math.round(trackW * f));
      HudChrome.smoothBox(g, trackX, ty, fillW, 4, 2.0F, 0.0F, HudChrome.accentFill(0.95F), 0);
      Slider s = new Slider(trackX, y - 2, trackW, 20, min, max, set);
      this.sliders.add(s);
      boolean hover = this.dragging != null && this.dragging.set == set || this.mx >= trackX - 4 && this.mx < trackX + trackW + 4 && this.my >= y - 2 && this.my < y + 18;
      int knob = hover ? 12 : 10;
      HudChrome.smoothBox(g, trackX + fillW - knob / 2, ty + 2 - knob / 2, knob, knob, knob / 2.0F, 0.0F, 0xFFFFFFFF, 0);
      this.text(g, v, plusX + 22, y + 5, TEXT);
   }

   private boolean toggle(GuiGraphicsExtractor g, String name, boolean on, int x, int y, int w, Runnable flip) {
      boolean hover = this.click(x, y, w, 20, () -> this.change(flip));
      HudChrome.smoothBox(g, x, y, w, 20, 5.0F, 0.5F, hover ? TILE_HOVER : TILE, EDGE);
      this.text(g, name, x + 7, y + 6, on ? TEXT : SOFT);
      // Small switch: knob right and accent when on.
      int sx = x + w - 26;
      int sy = y + 5;
      HudChrome.smoothBox(g, sx, sy, 20, 10, 5.0F, 0.0F, on ? HudChrome.accentFill(0.95F) : 0xFF3A3A44, 0);
      // Dark knob on a light accent, so on and off never look alike.
      int knob = on && lum(ModMenuPrefs.accentArgb()) > 0.6F ? 0xFF101014 : 0xFFFFFFFF;
      HudChrome.smoothBox(g, on ? sx + 11 : sx + 1, sy + 1, 8, 8, 4.0F, 0.0F, knob, 0);
      return hover;
   }

   /** Fully saturated color for a hue in degrees. */
   private static int hueRgb(int hue) {
      return java.awt.Color.HSBtoRGB(hue / 360.0F, 0.85F, 1.0F) & 0xFFFFFF;
   }

   private void button(GuiGraphicsExtractor g, String label, int x, int y, int w, boolean primary, Runnable action) {
      boolean hover = this.click(x, y, w, 22, action);
      int fill = primary ? (hover ? HudChrome.accentBright(1.0F) : HudChrome.accentFill(0.92F)) : (hover ? TILE_HOVER : TILE);
      HudChrome.smoothBox(g, x, y, w, 22, 6.0F, primary ? 0.0F : 0.5F, fill, EDGE);
      int luminance = ModMenuPrefs.accentArgb();
      float l = ((luminance >> 16 & 0xFF) * 0.299F + (luminance >> 8 & 0xFF) * 0.587F + (luminance & 0xFF) * 0.114F) / 255.0F;
      this.centered(g, label, x + w / 2, y + 7, primary && l > 0.6F ? 0xFF101014 : TEXT);
   }

   /** A color only shows when Invert is off (inverting ignores color), so picking one turns Invert off. */
   private void pickColor(String c) {
      this.change(() -> {
         ModMenuPrefs.setCrosshairColor(c);
         ModMenuPrefs.setOpt("crosshair_invert", false);
      });
   }

   /** Every edit also turns the custom crosshair on, so changes always show in game. */
   private void change(Runnable edit) {
      edit.run();
      if (!ModMenuPrefs.on("crosshair")) {
         ModMenuPrefs.setEnabled("crosshair", true);
      }
   }

   private void reset() {
      this.change(() -> {
         ModMenuPrefs.setCrosshairStyle("cross");
         ModMenuPrefs.setCrosshairColor("accent");
         ModMenuPrefs.setCrosshairSize(16);
         ModMenuPrefs.setCrosshairGap(4);
         ModMenuPrefs.setCrosshairThickness(2);
         ModMenuPrefs.setCrosshairOutline(true);
         ModMenuPrefs.setCrosshairDot(false);
         ModMenuPrefs.setCrosshairDynamic(true);
         ModMenuPrefs.setCrosshairShowInF5(true);
         ModMenuPrefs.setCrosshairOpacity(100);
         ModMenuPrefs.setCrosshairOutlineColor("#000000");
         ModMenuPrefs.setOpt("crosshair_invert", false);
         ModMenuPrefs.setOpt("crosshair_cooldown", false);
      });
   }

   private boolean click(int x, int y, int w, int h, Runnable action) {
      this.clicks.add(new Click(x, y, x + w, y + h, action));
      return this.mx >= x && this.my >= y && this.mx < x + w && this.my < y + h;
   }

   public boolean mouseClicked(MouseButtonEvent event, boolean doubleClick) {
      if (event.button() != InputConstants.MOUSE_BUTTON_LEFT) {
         return super.mouseClicked(event, doubleClick);
      }

      double x = event.x() / this.ui;
      double y = event.y() / this.ui;
      if (this.picker != null) {
         if (!this.picker.contains(x, y) || !this.picker.mouseClicked(x, y)) {
            this.picker = null;
         }
         return true;
      }

      for (Slider s : this.sliders) {
         if (x >= s.x - 4 && x < s.x + s.w + 4 && y >= s.y && y < s.y + s.h) {
            this.dragging = s;
            this.dragTo(x);
            return true;
         }
      }

      for (Click c : this.clicks) {
         if (x >= c.x0 && y >= c.y0 && x < c.x1 && y < c.y1) {
            ChatKeySounds.uiClick();
            c.action.run();
            return true;
         }
      }

      return true;
   }

   public boolean mouseDragged(MouseButtonEvent event, double dx, double dy) {
      if (this.picker != null && this.picker.isDragging()) {
         this.picker.drag(event.x() / this.ui, event.y() / this.ui);
         return true;
      }

      if (this.dragging != null) {
         this.dragTo(event.x() / this.ui);
         return true;
      }

      return super.mouseDragged(event, dx, dy);
   }

   public boolean mouseReleased(MouseButtonEvent event) {
      this.dragging = null;
      if (this.picker != null) {
         this.picker.release();
      }
      return super.mouseReleased(event);
   }

   /** Only writes when the whole-number value actually changes, not on every mouse move. */
   private void dragTo(double x) {
      Slider s = this.dragging;
      float f = (float)Math.max(0.0, Math.min(1.0, (x - s.x) / s.w));
      int v = s.min + Math.round(f * (s.max - s.min));
      if (v != s.last) {
         s.last = v;
         this.change(() -> s.set.accept(v));
      }
   }

   public boolean keyPressed(KeyEvent event) {
      if (this.picker != null) {
         if (!this.picker.keyPressed(event.key(), event.modifiers())) {
            this.picker = null;
         }
         return true;
      }

      if (event.key() == InputConstants.KEY_ESCAPE) {
         this.goBack();
         return true;
      }

      return super.keyPressed(event);
   }

   public boolean charTyped(net.minecraft.client.input.CharacterEvent event) {
      if (this.picker != null) {
         for (char c : event.codepointAsString().toCharArray()) {
            this.picker.typed(c);
         }
         return true;
      }
      return super.charTyped(event);
   }

   public void onClose() {
      this.goBack();
   }

   private void goBack() {
      ModMenuPrefs.setAdjusting(false);
      ModMenuController.suppressBriefly();
      Minecraft mc = this.minecraft;
      if (mc != null) {
         mc.gui.setScreen(this.parent);
      }
   }

   private Component styled(String s) {
      return Component.literal(s).withStyle(FONT);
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

   /** Tile captions at 75% so six of them fit under the shape tiles. */
   private void centeredSmall(GuiGraphicsExtractor g, String s, int cx, int y, int color) {
      Matrix3x2fStack pose = g.pose();
      pose.pushMatrix();
      pose.translate(cx, y);
      pose.scale(0.75F, 0.75F);
      this.text(g, s, -this.textW(s) / 2, 0, color);
      pose.popMatrix();
   }

   private static float lum(int argb) {
      return ((argb >> 16 & 0xFF) * 0.299F + (argb >> 8 & 0xFF) * 0.587F + (argb & 0xFF) * 0.114F) / 255.0F;
   }

   private record Click(int x0, int y0, int x1, int y1, Runnable action) {
   }

   private static final class Slider {
      final int x;
      final int y;
      final int w;
      final int h;
      final int min;
      final int max;
      final java.util.function.IntConsumer set;
      int last = Integer.MIN_VALUE;

      Slider(int x, int y, int w, int h, int min, int max, java.util.function.IntConsumer set) {
         this.x = x;
         this.y = y;
         this.w = w;
         this.h = h;
         this.min = min;
         this.max = max;
         this.set = set;
      }
   }
}
