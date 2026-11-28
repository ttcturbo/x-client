package com.xclienthud;

import com.mojang.blaze3d.platform.InputConstants;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.EditBox;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.FontDescription;
import net.minecraft.network.chat.FontDescription.Resource;
import net.minecraft.network.chat.Style;
import net.minecraft.resources.Identifier;

/**
 * Media Player in the HUD menu: paste a YouTube or video link and it plays in a HUD over the game, the same player
 * as the launcher's Video HUD. Open chat (or press Use player) to pause, scrub, drag or resize it.
 */
public final class MediaPlayerScreen extends Screen {
   private static final int TEXT = -592646;
   private static final int MUTE = -6646108;
   private static final int IDLE = 419430399;
   private static final int HOVER = 587202559;
   private static final FontDescription MENU_FONT = new Resource(Identifier.fromNamespaceAndPath("xclienthud", "hud"));
   private final Screen parent;
   private EditBox link;
   private int menuX;
   private int menuY;
   private int menuW;
   private int menuH;
   private final int[] backRect = new int[4];
   private final int[] enableRect = new int[4];
   private final int[] pasteRect = new int[4];
   private final int[] playRect = new int[4];
   private final int[] stopRect = new int[4];
   private final int[] hideRect = new int[4];
   private final int[] useRect = new int[4];

   public MediaPlayerScreen(Screen parent) {
      super(Component.literal("Media Player"));
      this.parent = parent;
   }

   @Override
   public boolean isPauseScreen() {
      return false;
   }

   @Override
   protected void init() {
      this.layout();
      String keep = this.link != null ? this.link.getValue() : lastLink();
      this.link = new EditBox(this.font, this.menuX + 14, this.menuY + 104, this.menuW - 28 - 74, 20, Component.literal("Video link"));
      this.link.setMaxLength(2048);
      this.link.setHint(Component.literal("YouTube link or direct video URL"));
      this.link.setValue(keep);
      this.addRenderableWidget(this.link);
      this.setInitialFocus(this.link);
   }

   private void layout() {
      this.menuW = Math.min(420, Math.max(300, this.width - 40));
      this.menuH = Math.min(250, Math.max(220, this.height - 40));
      this.menuX = (this.width - this.menuW) / 2;
      this.menuY = (this.height - this.menuH) / 2;
      set(this.backRect, this.menuX + 14, this.menuY + 14, 64, 22);
      set(this.enableRect, this.menuX + this.menuW - 14 - 90, this.menuY + 40, 90, 22);
      set(this.pasteRect, this.menuX + this.menuW - 14 - 66, this.menuY + 103, 66, 22);
      int row = this.menuY + 136;
      int gap = 8;
      int w = (this.menuW - 28 - gap * 3) / 4;
      set(this.playRect, this.menuX + 14, row, w, 22);
      set(this.stopRect, this.menuX + 14 + (w + gap), row, w, 22);
      set(this.hideRect, this.menuX + 14 + (w + gap) * 2, row, w, 22);
      set(this.useRect, this.menuX + 14 + (w + gap) * 3, row, w, 22);
   }

   @Override
   public void extractRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick) {
      this.extractTransparentBackground(g);
      g.fill(0, 0, this.width, this.height, 1073741824);
      HudChrome.roundFill(g, this.menuX, this.menuY, this.menuW, this.menuH, 14, -1206774240);
      this.drawText(g, "← Back", this.backRect[0] + 10, this.backRect[1] + 6, hit(this.backRect, mouseX, mouseY) ? TEXT : MUTE);
      this.drawText(g, "Media Player", this.menuX + 14, this.menuY + 44, TEXT);
      this.drawText(g, "Videos play in a HUD over the game, like the X Client app.", this.menuX + 14, this.menuY + 62, MUTE);

      boolean on = ModMenuPrefs.on(MediaView.FEATURE);
      this.button(g, this.enableRect, on ? "Enabled" : "Disabled", mouseX, mouseY, on);
      this.drawText(g, "Link", this.menuX + 14, this.menuY + 90, MUTE);
      this.button(g, this.pasteRect, "Paste", mouseX, mouseY, false);

      boolean ready = on && MediaView.connected();
      boolean playing = MediaView.hasVideo();
      this.button(g, this.playRect, "Play", mouseX, mouseY, ready && !this.link.getValue().isBlank());
      this.button(g, this.stopRect, "Stop", mouseX, mouseY, false);
      this.button(g, this.hideRect, MediaView.isUserHidden() ? "Show" : "Hide", mouseX, mouseY, false);
      this.button(g, this.useRect, "Use player", mouseX, mouseY, false);

      String state;
      if (!MediaView.connected()) {
         state = "Waiting for X Client. Keep the launcher open while you play.";
      } else if (!on) {
         state = "Turn the Media Player on to play videos.";
      } else if (!MediaView.status().isBlank()) {
         state = MediaView.status();
      } else {
         state = playing ? "Playing." : "Nothing playing.";
      }
      this.drawText(g, this.fit(state, this.menuW - 28), this.menuX + 14, this.menuY + 172, playing ? TEXT : MUTE);
      this.drawText(g, "Open chat (or Use player) to pause, skip, scrub, drag it,", this.menuX + 14, this.menuY + this.menuH - 44, MUTE);
      this.drawText(g, "or resize it from the bottom corners.", this.menuX + 14, this.menuY + this.menuH - 30, MUTE);
      super.extractRenderState(g, mouseX, mouseY, partialTick);
   }

   private void button(GuiGraphicsExtractor g, int[] r, String label, int mx, int my, boolean accent) {
      int fill = accent ? HudChrome.accentFill(hit(r, mx, my) ? 0.45F : 0.35F) : (hit(r, mx, my) ? HOVER : IDLE);
      HudChrome.roundFill(g, r[0], r[1], r[2], r[3], 9, fill);
      int tw = this.font.width(Component.literal(label).withStyle(Style.EMPTY.withFont(MENU_FONT)));
      this.drawText(g, label, r[0] + (r[2] - tw) / 2, r[1] + 7, TEXT);
   }

   @Override
   public boolean mouseClicked(MouseButtonEvent event, boolean doubleClick) {
      if (event.button() != InputConstants.MOUSE_BUTTON_LEFT) {
         return super.mouseClicked(event, doubleClick);
      }
      double mx = event.x();
      double my = event.y();
      Minecraft mc = this.minecraft;
      if (hit(this.backRect, mx, my)) {
         if (mc != null) {
            mc.gui.setScreen(this.parent);
         }
         return true;
      }
      if (hit(this.enableRect, mx, my)) {
         ModMenuPrefs.setEnabled(MediaView.FEATURE, !ModMenuPrefs.on(MediaView.FEATURE));
         ChatKeySounds.uiClick();
         return true;
      }
      if (hit(this.pasteRect, mx, my)) {
         if (mc != null) {
            String clip = mc.keyboardHandler.getClipboard();
            if (clip != null && !clip.isBlank()) {
               this.link.setValue(clip.trim());
            }
         }
         ChatKeySounds.uiClick();
         return true;
      }
      if (hit(this.playRect, mx, my)) {
         this.playLink();
         return true;
      }
      if (hit(this.stopRect, mx, my)) {
         MediaView.stop();
         ChatKeySounds.uiClick();
         return true;
      }
      if (hit(this.hideRect, mx, my)) {
         MediaView.setUserHidden(!MediaView.isUserHidden());
         ChatKeySounds.uiClick();
         return true;
      }
      if (hit(this.useRect, mx, my)) {
         ChatKeySounds.uiClick();
         if (mc != null) {
            MediaView.setUserHidden(false);
            mc.gui.setScreen(new MediaInteractScreen());
         }
         return true;
      }
      return super.mouseClicked(event, doubleClick);
   }

   private void playLink() {
      String url = this.link.getValue().trim();
      if (url.isEmpty() || !ModMenuPrefs.on(MediaView.FEATURE) || !MediaView.connected()) {
         return;
      }
      saveLastLink(url);
      MediaView.setUserHidden(false);
      MediaView.play(url);
      ChatKeySounds.uiClick();
   }

   @Override
   public boolean keyPressed(KeyEvent event) {
      if (event.key() == InputConstants.KEY_ESCAPE) {
         if (this.minecraft != null) {
            this.minecraft.gui.setScreen(this.parent);
         }
         return true;
      }
      if ((event.key() == InputConstants.KEY_RETURN || event.key() == InputConstants.KEY_NUMPADENTER) && this.link.isFocused()) {
         this.playLink();
         return true;
      }
      return super.keyPressed(event);
   }

   private String fit(String s, int max) {
      if (this.font.width(s) <= max) {
         return s;
      }
      String out = s;
      while (out.length() > 1 && this.font.width(out + "…") > max) {
         out = out.substring(0, out.length() - 1);
      }
      return out + "…";
   }

   private void drawText(GuiGraphicsExtractor g, String s, int x, int y, int color) {
      g.text(this.font, Component.literal(s).withStyle(Style.EMPTY.withFont(MENU_FONT)), x, y, color, false);
   }

   private static void set(int[] r, int x, int y, int w, int h) {
      r[0] = x;
      r[1] = y;
      r[2] = w;
      r[3] = h;
   }

   private static boolean hit(int[] r, double mx, double my) {
      return r[2] > 0 && mx >= r[0] && my >= r[1] && mx < r[0] + r[2] && my < r[1] + r[3];
   }

   private static Path lastLinkFile() {
      String appData = System.getenv("APPDATA");
      Path base = appData != null ? Path.of(appData) : Path.of(System.getProperty("user.home"));
      return base.resolve(".xclient").resolve("media-player-last.txt");
   }

   private static String lastLink() {
      try {
         return Files.readString(lastLinkFile(), StandardCharsets.UTF_8).trim();
      } catch (Exception e) {
         return "";
      }
   }

   private static void saveLastLink(String url) {
      try {
         Files.writeString(lastLinkFile(), url, StandardCharsets.UTF_8);
      } catch (Exception ignored) {
      }
   }
}
