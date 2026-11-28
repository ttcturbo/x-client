package com.xclienthud;

import com.mojang.blaze3d.platform.InputConstants;

import java.io.File;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.FontDescription.Resource;
import net.minecraft.network.chat.Style;
import net.minecraft.resources.Identifier;
import net.minecraft.util.Util;
import org.joml.Matrix3x2fStack;

/**
 * Client Tools, opened from the Esc menu: restart the whole game (the launcher relaunches it),
 * rejoin the server after a restart, reload resource packs and open the game's folders.
 */
public final class XToolsScreen extends Screen {
   private static final int CARD_W = 212;
   private static final int PAD = 12;
   private static final int GAP = 4;
   private static final int ROW_H = 22;
   private static final int PRIMARY_H = 26;
   private static final int HEADER_H = 16;

   private static final int CARD = 0xEC0E0E12;
   private static final int CARD_EDGE = 0x24FFFFFF;
   private static final int SHADOW = 0x60000000;
   private static final int BUTTON = 0x12FFFFFF;
   private static final int BUTTON_HOVER = 0x26FFFFFF;
   private static final int BUTTON_EDGE = 0x14FFFFFF;
   private static final int BUTTON_EDGE_HOVER = 0x38FFFFFF;
   private static final int LINE = 0x14FFFFFF;
   private static final int TEXT = 0xFFF4F4F7;
   private static final int SOFT = 0xFFC4C4CE;
   private static final int MUTE = 0xFF7E7E8A;
   private static final Style FONT = Style.EMPTY.withFont(new Resource(Identifier.fromNamespaceAndPath("xclienthud", "hud")));

   private final Screen parent;
   private final List<Click> clicks = new ArrayList<>();
   private final Map<String, Float> glow = new HashMap<>();
   private final long openedAt = System.currentTimeMillis();
   private long lastFrame = this.openedAt;
   private String status = "";
   private float ui = 1.0F;
   private int mx;
   private int my;

   public XToolsScreen(Screen parent) {
      super(Component.literal("Client Tools"));
      this.parent = parent;
   }

   private boolean canRejoin() {
      return GameCommands.currentServer(this.minecraft) != null;
   }

   private int cardH() {
      int rows = (this.canRejoin() ? 1 : 0) + 2;
      return PAD + HEADER_H + 10 + PRIMARY_H + 6 + (ROW_H + GAP) * rows - GAP + 17 + ROW_H + 8 + 9 + PAD;
   }

   private float fitScale(int cardH) {
      return Math.min(1.0F, Math.min((this.width - 16) / (float)CARD_W, (this.height - 16) / (float)cardH));
   }

   public void extractRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick) {
      this.clicks.clear();
      long now = System.currentTimeMillis();
      float dt = Math.min(0.1F, (now - this.lastFrame) / 1000.0F);
      this.lastFrame = now;
      float t = Math.min(1.0F, (now - this.openedAt) / 170.0F);
      float ease = 1.0F - (1.0F - t) * (1.0F - t) * (1.0F - t);

      int cardH = this.cardH();
      g.fill(0, 0, this.width, this.height, HudChrome.withAlpha(0, 0.5F));
      this.ui = this.fitScale(cardH);
      this.mx = (int)Math.floor(mouseX / this.ui);
      this.my = (int)Math.floor(mouseY / this.ui);
      int x = Math.round((this.width / this.ui - CARD_W) / 2.0F);
      int y = Math.round((this.height / this.ui - cardH) / 2.0F);

      Matrix3x2fStack pose = g.pose();
      pose.pushMatrix();
      float s = 0.97F + 0.03F * ease;
      float cx = this.width / 2.0F;
      float cy = this.height / 2.0F;
      pose.translate(cx, cy + (1.0F - ease) * 5.0F);
      pose.scale(s, s);
      pose.translate(-cx, -cy);
      pose.scale(this.ui, this.ui);

      HudChrome.smoothBox(g, x - 1, y + 2, CARD_W + 2, cardH + 2, 11.0F, 0.0F, SHADOW, 0);
      HudChrome.smoothBox(g, x, y, CARD_W, cardH, 10.0F, 0.5F, CARD, CARD_EDGE);

      int left = x + PAD;
      int inner = CARD_W - PAD * 2;
      int half = (inner - GAP) / 2;
      int right = left + inner - half;
      int row = y + PAD;

      MenuIcons.draw(g, "gear", left + 1, row + 1, HEADER_H - 2);
      this.text(g, "CLIENT TOOLS", left + HEADER_H + 6, row + 4, TEXT);
      row += HEADER_H + 10;

      boolean busy = GameCommands.isPending();
      this.primary(g, busy ? "Restarting..." : "Restart Minecraft", left, row, inner, dt, busy ? null : () -> this.restart(false));
      row += PRIMARY_H + 6;

      if (this.canRejoin()) {
         this.button(g, busy ? "Restarting..." : "Restart & Rejoin Server", left, row, inner, dt, busy ? null : () -> this.restart(true));
         row += ROW_H + GAP;
      }

      this.button(g, "Reload Resources", left, row, half, dt, this::reloadResources);
      this.button(g, "Game Folder", right, row, half, dt, () -> this.open(this.minecraft.gameDirectory.toPath()));
      row += ROW_H + GAP;
      this.button(g, "Screenshots", left, row, half, dt, () -> this.open(this.minecraft.gameDirectory.toPath().resolve("screenshots")));
      this.button(g, "Logs", right, row, half, dt, () -> this.open(this.minecraft.gameDirectory.toPath().resolve("logs")));
      row += ROW_H + 8;
      g.fill(left, row, left + inner, row + 1, LINE);
      row += 8;

      this.button(g, "Back", left, row, inner, dt, this::onClose);
      row += ROW_H + 8;

      String line = !this.status.isEmpty() ? this.status
         : busy ? "Closing Minecraft. X Client will start it again." : "Restart closes Minecraft and opens it again.";
      this.text(g, this.fit(line, inner), left, row, MUTE);
      pose.popMatrix();
   }

   private void restart(boolean rejoin) {
      this.status = "";
      GameCommands.requestRestart(this.minecraft, rejoin, msg -> this.status = msg);
   }

   private void reloadResources() {
      this.status = "Reloading resources...";
      this.minecraft.reloadResourcePacks();
   }

   private void open(Path dir) {
      try {
         Files.createDirectories(dir);
         File f = dir.toFile();
         Compat.open(f.toPath());
         this.status = "Opened " + dir.getFileName();
      } catch (Exception e) {
         this.status = "Couldn't open that folder.";
      }
   }

   public void onClose() {
      this.minecraft.gui.setScreen(this.parent);
   }

   public boolean isPauseScreen() {
      return true;
   }

   private void primary(GuiGraphicsExtractor g, String label, int x, int y, int w, float dt, Runnable action) {
      float hot = this.hover(label, x, y, w, PRIMARY_H, dt, action);
      int fill = HudChrome.lerpArgb(HudChrome.accentFill(0.92F), HudChrome.accentBright(1.0F), hot);
      if (action == null) {
         fill = HudChrome.accentFill(0.45F);
      }

      HudChrome.smoothBox(g, x, y, w, PRIMARY_H, 6.0F, 0.0F, fill, 0);
      this.centered(g, label, x + w / 2, y + 9, luminance(ModMenuPrefs.accentArgb()) > 0.6F ? 0xFF101014 : TEXT);
   }

   private void button(GuiGraphicsExtractor g, String label, int x, int y, int w, float dt, Runnable action) {
      float hot = this.hover(label, x, y, w, ROW_H, dt, action);
      HudChrome.smoothBox(g, x, y, w, ROW_H, 6.0F, 0.5F, HudChrome.lerpArgb(BUTTON, BUTTON_HOVER, hot), HudChrome.lerpArgb(BUTTON_EDGE, BUTTON_EDGE_HOVER, hot));
      this.centered(g, label, x + w / 2, y + 7, action == null ? MUTE : HudChrome.lerpArgb(SOFT, TEXT, hot));
   }

   private float hover(String id, int x, int y, int w, int h, float dt, Runnable action) {
      if (action != null) {
         this.clicks.add(new Click(x, y, x + w, y + h, action));
      }

      boolean over = action != null && this.mx >= x && this.my >= y && this.mx < x + w && this.my < y + h;
      float now = this.glow.getOrDefault(id, 0.0F);
      float next = over ? Math.min(1.0F, now + dt * 12.0F) : Math.max(0.0F, now - dt * 9.0F);
      this.glow.put(id, next);
      return next;
   }

   public boolean mouseClicked(MouseButtonEvent event, boolean doubleClick) {
      if (event.button() == InputConstants.MOUSE_BUTTON_LEFT) {
         double x = event.x() / this.ui;
         double y = event.y() / this.ui;
         for (Click c : this.clicks) {
            if (x >= c.x0 && y >= c.y0 && x < c.x1 && y < c.y1) {
               ChatKeySounds.uiClick();
               c.action.run();
               return true;
            }
         }
      }

      return super.mouseClicked(event, doubleClick);
   }

   private static float luminance(int argb) {
      return ((argb >> 16 & 0xFF) * 0.299F + (argb >> 8 & 0xFF) * 0.587F + (argb & 0xFF) * 0.114F) / 255.0F;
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
