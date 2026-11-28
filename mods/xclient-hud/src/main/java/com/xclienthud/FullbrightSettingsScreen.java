package com.xclienthud;

import com.mojang.blaze3d.platform.InputConstants;

import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.FontDescription;
import net.minecraft.network.chat.Style;
import net.minecraft.network.chat.FontDescription.Resource;
import net.minecraft.resources.Identifier;

public final class FullbrightSettingsScreen extends Screen {
   private static final int PAD = 14;
   private static final int BG = -1206774240;
   private static final int TEXT = -592646;
   private static final int MUTE = -6646108;
   private static final FontDescription MENU_FONT = new Resource(Identifier.fromNamespaceAndPath("xclienthud", "hud"));
   private final Screen parent;
   private int menuX;
   private int menuY;
   private int menuW;
   private int menuH;
   private final int[] backRect = new int[4];
   private final int[] enableRect = new int[4];
   private final int[] minusRect = new int[4];
   private final int[] plusRect = new int[4];

   public FullbrightSettingsScreen(Screen parent) {
      super(Component.literal("Fullbright"));
      this.parent = parent;
   }

   public boolean isPauseScreen() {
      return false;
   }

   protected void init() {
      this.layout();
   }

   private void layout() {
      this.menuW = Math.min(400, Math.max(280, this.width - 40));
      this.menuH = Math.min(230, Math.max(180, this.height - 40));
      this.menuX = (this.width - this.menuW) / 2;
      this.menuY = (this.height - this.menuH) / 2;
      this.backRect[0] = this.menuX + 14;
      this.backRect[1] = this.menuY + 14;
      this.backRect[2] = 64;
      this.backRect[3] = 22;
      this.enableRect[0] = this.menuX + this.menuW - 14 - 90;
      this.enableRect[1] = this.menuY + 56;
      this.enableRect[2] = 90;
      this.enableRect[3] = 22;
      int right = this.menuX + this.menuW - 14;
      this.plusRect[0] = right - 28;
      this.plusRect[1] = this.menuY + 108;
      this.plusRect[2] = 28;
      this.plusRect[3] = 22;
      this.minusRect[0] = right - 100;
      this.minusRect[1] = this.menuY + 108;
      this.minusRect[2] = 28;
      this.minusRect[3] = 22;
   }

   public void extractRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick) {
      this.extractTransparentBackground(g);
      this.layout();
      g.fill(0, 0, this.width, this.height, 1073741824);
      HudChrome.roundFill(g, this.menuX, this.menuY, this.menuW, this.menuH, 14, -1206774240);
      this.drawText(g, "← Back", this.backRect[0] + 10, this.backRect[1] + 6, hit(this.backRect, mouseX, mouseY) ? -592646 : -6646108);
      this.drawText(g, "Fullbright", this.menuX + 14, this.menuY + 40, -592646);
      this.drawText(g, "Brighter caves + warmer, more colorful light.", this.menuX + 14, this.menuY + 58, -6646108);
      boolean on = ModMenuPrefs.on("fullbright");
      HudChrome.roundFill(
         g,
         this.enableRect[0],
         this.enableRect[1],
         this.enableRect[2],
         this.enableRect[3],
         10,
         on ? HudChrome.accentFill(0.35F) : (hit(this.enableRect, mouseX, mouseY) ? 587202559 : 419430399)
      );
      this.drawText(g, on ? "Enabled" : "Disabled", this.enableRect[0] + 14, this.enableRect[1] + 6, -592646);
      this.drawText(g, "Strength (1 soft · 20 vivid)", this.menuX + 14, this.menuY + 112, -6646108);
      int strength = ModMenuPrefs.fullbrightStrength();
      HudChrome.roundFill(
         g,
         this.minusRect[0],
         this.minusRect[1],
         this.minusRect[2],
         this.minusRect[3],
         7,
         hit(this.minusRect, mouseX, mouseY) ? HudChrome.accentFill(0.28F) : 419430399
      );
      HudChrome.roundFill(
         g,
         this.plusRect[0],
         this.plusRect[1],
         this.plusRect[2],
         this.plusRect[3],
         7,
         hit(this.plusRect, mouseX, mouseY) ? HudChrome.accentFill(0.28F) : 419430399
      );
      this.drawText(g, "−", this.minusRect[0] + 10, this.minusRect[1] + 6, -592646);
      this.drawText(g, String.valueOf(strength), this.minusRect[0] + 40, this.minusRect[1] + 6, -592646);
      this.drawText(g, "+", this.plusRect[0] + 9, this.plusRect[1] + 6, -592646);
      this.drawText(g, "Client-side lightmap only. Others won't see this.", this.menuX + 14, this.menuY + this.menuH - 28, -6646108);
   }

   public boolean mouseClicked(MouseButtonEvent event, boolean doubleClick) {
      if (event.button() != InputConstants.MOUSE_BUTTON_LEFT) {
         return super.mouseClicked(event, doubleClick);
      }

      this.layout();
      double mx = event.x();
      double my = event.y();
      if (hit(this.backRect, mx, my)) {
         Minecraft mc = this.minecraft;
         if (mc != null) {
            mc.gui.setScreen(this.parent);
         }

         return true;
      } else if (hit(this.enableRect, mx, my)) {
         ModMenuPrefs.setEnabled("fullbright", !ModMenuPrefs.on("fullbright"));
         ChatKeySounds.uiClick();
         return true;
      } else if (hit(this.minusRect, mx, my)) {
         ModMenuPrefs.setFullbrightStrength(ModMenuPrefs.fullbrightStrength() - 1);
         ChatKeySounds.uiClick();
         return true;
      } else if (hit(this.plusRect, mx, my)) {
         ModMenuPrefs.setFullbrightStrength(ModMenuPrefs.fullbrightStrength() + 1);
         ChatKeySounds.uiClick();
         return true;
      } else {
         return true;
      }
   }

   public boolean keyPressed(KeyEvent event) {
      if (event.key() == InputConstants.KEY_ESCAPE) {
         Minecraft mc = this.minecraft;
         if (mc != null) {
            mc.gui.setScreen(this.parent);
         }

         return true;
      } else {
         return super.keyPressed(event);
      }
   }

   private void drawText(GuiGraphicsExtractor g, String s, int x, int y, int color) {
      g.text(this.font, Component.literal(s).withStyle(Style.EMPTY.withFont(MENU_FONT)), x, y, color, false);
   }

   private static boolean hit(int[] r, double mx, double my) {
      return r[2] > 0 && mx >= r[0] && my >= r[1] && mx < r[0] + r[2] && my < r[1] + r[3];
   }
}
