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

/** Hitboxes options: box color, and the look-direction arrow (on/off + color). */
public final class HitboxSettingsScreen extends Screen {
   private static final int W = 300;
   private static final int ROW = 40;
   private static final int TEXT = 0xFFF2F2F5;
   private static final int MUTE = 0xFF9A9AA6;
   private static final int LINE = 0x14FFFFFF;
   private static final Style FONT = Style.EMPTY.withFont(new Resource(Identifier.fromNamespaceAndPath("xclienthud", "menu")));
   private static final Style TITLE = Style.EMPTY.withFont(new Resource(Identifier.fromNamespaceAndPath("xclienthud", "menu_title")));

   private final Screen parent;
   private final List<Hit> hits = new ArrayList<>();
   private int mx;
   private int my;

   public HitboxSettingsScreen(Screen parent) {
      super(Component.literal("Hitboxes"));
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
      g.fill(0, 0, this.width, this.height, 0x66000000);
      int h = 52 + ROW * 3 + 44;
      int x = (this.width - W) / 2;
      int y = (this.height - h) / 2;
      HudChrome.smoothBox(g, x - 2, y + 4, W + 4, h + 4, 14.0F, 0.0F, 0x66000000, 0);
      HudChrome.smoothBox(g, x, y, W, h, 12.0F, 0.5F, 0xF2101014, 0x1FFFFFFF);
      MenuIcons.draw(g, "hitboxes", x + 16, y + 14, 18);
      g.text(this.font, Component.literal("Hitboxes").withStyle(TITLE), x + 42, y + 19, TEXT, false);
      this.text(g, "Shows every entity's box, like F3 + B", x + 16, y + 38, MUTE);

      int ry = y + 52;
      boolean arrow = ModMenuPrefs.opt("hitbox_arrow", true);
      this.colorRow(g, x, ry, "Hitbox color", "The box around players and mobs", ModuleController.hitboxColor(), () -> this.pick("Hitbox color",
         ModuleController.hitboxColor(), ModuleController::setHitboxColor));
      ry += ROW;
      this.row(g, x, ry, "Look arrow", "The line showing where they're looking");
      int sx = x + W - 16 - 30;
      this.hits.add(new Hit(sx - 4, ry + 8, 38, 24, () -> ModMenuPrefs.setOpt("hitbox_arrow", !ModMenuPrefs.opt("hitbox_arrow", true))));
      this.miniSwitch(g, sx, ry + 12, arrow);
      ry += ROW;
      if (arrow) {
         this.colorRow(g, x, ry, "Arrow color", "Color of the look arrow", ModuleController.hitboxArrowColor(), () -> this.pick("Arrow color",
            ModuleController.hitboxArrowColor(), ModuleController::setHitboxArrowColor));
      } else {
         this.row(g, x, ry, "Arrow color", "Turn the look arrow on to change it");
      }

      int bw = 90;
      int bx = x + W - 16 - bw;
      int by = y + h - 34;
      boolean hover = this.hot(bx, by, bw, 22);
      HudChrome.smoothBox(g, bx, by, bw, 22, 7.0F, 0.0F, HudChrome.accentFill(hover ? 1.0F : 0.85F), 0);
      this.centered(g, "Done", bx + bw / 2, by + 8, onAccent());
      this.hits.add(new Hit(bx, by, bw, 22, this::onClose));
   }

   private void row(GuiGraphicsExtractor g, int x, int y, String label, String desc) {
      g.fill(x + 12, y, x + W - 12, y + 1, LINE);
      this.text(g, label, x + 16, y + 9, TEXT);
      this.text(g, desc, x + 16, y + 22, MUTE);
   }

   private void colorRow(GuiGraphicsExtractor g, int x, int y, String label, String desc, String color, Runnable open) {
      this.row(g, x, y, label, desc);
      int sw = 22;
      int sx = x + W - 16 - sw;
      boolean hover = this.hot(sx - 2, y + 7, sw + 4, sw + 4);
      HudChrome.smoothBox(g, sx, y + 9, sw, sw, 7.0F, 1.0F, 0xFF000000 | ModMenuPrefs.resolveColor(color), hover ? 0xFFFFFFFF : 0x55FFFFFF);
      this.hits.add(new Hit(sx - 2, y + 7, sw + 4, sw + 4, open));
   }

   private void pick(String title, String current, java.util.function.Consumer<String> set) {
      if (this.minecraft != null) {
         this.minecraft.gui.setScreen(new ColorPickScreen(this, title, ModMenuPrefs.resolveColor(current), set));
      }
   }

   private void miniSwitch(GuiGraphicsExtractor g, int x, int y, boolean on) {
      HudChrome.smoothBox(g, x, y, 30, 16, 8.0F, 0.0F, on ? HudChrome.accentFill(0.95F) : 0xFF3A3A44, 0);
      HudChrome.smoothBox(g, on ? x + 16 : x + 2, y + 2, 12, 12, 6.0F, 0.0F, on && onAccent() == 0xFF101014 ? 0xFF101014 : 0xFFFFFFFF, 0);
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
