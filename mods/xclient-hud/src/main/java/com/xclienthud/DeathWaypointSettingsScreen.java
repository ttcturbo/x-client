package com.xclienthud;

import com.mojang.blaze3d.platform.InputConstants;

import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.network.chat.Component;

public final class DeathWaypointSettingsScreen extends Screen {
   private static final int PAD = 14;
   private static final int BG = -183891444;
   private static final int LINE = 452984831;
   private static final int TEXT = -724233;
   private static final int MUTE = -8751482;
   private static final int ACCENT = -8635667;
   private final Screen parent;
   private int menuX;
   private int menuY;
   private int menuW;
   private int menuH;
   private final int[] backRect = new int[4];
   private final int[] minusRect = new int[4];
   private final int[] plusRect = new int[4];

   public DeathWaypointSettingsScreen(Screen parent) {
      super(Component.literal("Death waypoints"));
      this.parent = parent;
   }

   public boolean isPauseScreen() {
      return true;
   }

   protected void init() {
      this.layout();
   }

   public void tick() {
      WaypointStore.tick();
      this.layout();
   }

   private void layout() {
      this.menuW = Math.min(420, Math.max(300, this.width - 40));
      this.menuH = Math.min(260, Math.max(200, this.height - 40));
      this.menuX = (this.width - this.menuW) / 2;
      this.menuY = (this.height - this.menuH) / 2;
      this.backRect[0] = this.menuX + 14;
      this.backRect[1] = this.menuY + 14;
      this.backRect[2] = 64;
      this.backRect[3] = 22;
      int cy = this.menuY + 110;
      this.minusRect[0] = this.menuX + this.menuW / 2 - 70;
      this.minusRect[1] = cy;
      this.minusRect[2] = 36;
      this.minusRect[3] = 28;
      this.plusRect[0] = this.menuX + this.menuW / 2 + 34;
      this.plusRect[1] = cy;
      this.plusRect[2] = 36;
      this.plusRect[3] = 28;
   }

   public void extractRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick) {
      this.extractTransparentBackground(g);
      this.layout();
      g.fill(0, 0, this.width, this.height, -1728053248);
      HudChrome.panel(g, this.menuX, this.menuY, this.menuW, this.menuH, -183891444, 452984831);
      g.fill(this.menuX, this.menuY, this.menuX + this.menuW, this.menuY + 2, -8635667);
      Font font = this.font;
      this.drawBtn(g, this.backRect, "Back", hit(this.backRect, mouseX, mouseY));
      g.text(font, "DEATH WAYPOINTS", this.menuX + 14 + 72, this.menuY + 14 + 6, -724233, false);
      g.text(font, "On death, place a marker at your location.", this.menuX + 14, this.menuY + 48, -8751482, false);
      g.text(font, "Older deaths past the keep limit are removed.", this.menuX + 14, this.menuY + 62, -8751482, false);
      int keep = WaypointStore.deathKeep();
      g.text(font, "Keep last deaths", this.menuX + 14, this.menuY + 90, -724233, false);
      this.drawBtn(g, this.minusRect, "−", hit(this.minusRect, mouseX, mouseY));
      String val = String.valueOf(keep);
      int tw = font.width(val);
      g.text(font, val, this.menuX + this.menuW / 2 - tw / 2, this.menuY + 118, -724233, false);
      this.drawBtn(g, this.plusRect, "+", hit(this.plusRect, mouseX, mouseY));
      g.text(font, "Recommended: 3", this.menuX + 14, this.menuY + this.menuH - 14 - 16, -8751482, false);
   }

   private void drawBtn(GuiGraphicsExtractor g, int[] r, String label, boolean hover) {
      HudChrome.panel(g, r[0], r[1], r[2], r[3], hover ? HudChrome.withAlpha(11032055, 0.18F) : -15461352, hover ? HudChrome.accentBorder(0.45F) : 452984831);
      int tw = this.font.width(label);
      g.text(this.font, label, r[0] + Math.max(1, (r[2] - tw) / 2), r[1] + (r[3] - 8) / 2, -1, false);
   }

   private static boolean hit(int[] r, double mx, double my) {
      return mx >= r[0] && mx <= r[0] + r[2] && my >= r[1] && my <= r[1] + r[3];
   }

   public boolean mouseClicked(MouseButtonEvent event, boolean doubleClick) {
      if (event.button() != InputConstants.MOUSE_BUTTON_LEFT) {
         return super.mouseClicked(event, doubleClick);
      }

      this.layout();
      double mx = event.x();
      double my = event.y();
      if (hit(this.backRect, mx, my)) {
         if (this.minecraft != null) {
            this.minecraft.gui.setScreen(this.parent);
         }

         return true;
      } else if (hit(this.minusRect, mx, my)) {
         WaypointStore.setDeathKeep(WaypointStore.deathKeep() - 1);
         return true;
      } else if (hit(this.plusRect, mx, my)) {
         WaypointStore.setDeathKeep(WaypointStore.deathKeep() + 1);
         return true;
      } else {
         return true;
      }
   }

   public void onClose() {
      if (this.minecraft != null) {
         this.minecraft.gui.setScreen(this.parent);
      }
   }
}
