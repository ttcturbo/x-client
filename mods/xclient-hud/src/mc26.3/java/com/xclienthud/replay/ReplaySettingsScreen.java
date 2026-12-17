package com.xclienthud.replay;

import com.mojang.blaze3d.platform.InputConstants;
import com.xclienthud.ChatKeySounds;
import com.xclienthud.ModMenuPrefs;
import java.util.ArrayList;
import java.util.List;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.network.chat.Component;

/** Replay options. */
final class ReplaySettingsScreen extends Screen {
   private static boolean watchingTab;
   private int row = 22;
   private final Screen parent;
   private final List<ReplayUi.Hit> hits = new ArrayList<>();
   private int mx;
   private int my;

   ReplaySettingsScreen(Screen parent) {
      super(Component.literal("Replay settings"));
      this.parent = parent;
   }

   @Override
   public boolean isPauseScreen() {
      return false;
   }

   @Override
   public void extractRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick) {
      this.hits.clear();
      this.mx = mouseX;
      this.my = mouseY;
      g.fill(0, 0, this.width, this.height, 0x66000000);
      int w = Math.min(this.width - 16, 300);
      this.row = Math.max(16, Math.min(22, (this.height - 4 - 108) / 7));
      int h = 66 + this.row * 7 + 8 + 34;
      int x = (this.width - w) / 2;
      int y = Math.max(2, (this.height - h) / 2);
      ReplayUi.window(g, x, y, w, h);
      ReplayUi.title(g, this.minecraft, "Replay settings", x + 16, y + 15);
      int tabW = (w - 32 - 4) / 2;
      ReplayUi.button(g, this.minecraft, this.hits, "Recording", x + 16, y + 36, tabW, 20, !watchingTab, mouseX, mouseY, () -> watchingTab = false);
      ReplayUi.button(g, this.minecraft, this.hits, "Watching", x + 20 + tabW, y + 36, tabW, 20, watchingTab, mouseX, mouseY, () -> watchingTab = true);
      int ry = y + 64;
      if (watchingTab) {
         this.choice(g, x, ry, w, "Start watching in", "replay_start_view", ReplaySettings.VIEWS, 0);
         this.choice(g, x, ry += this.row, w, "Starting speed", "replay_start_speed", ReplaySettings.START_SPEEDS, 2);
         this.choice(g, x, ry += this.row, w, "Skip length", "replay_skip", ReplaySettings.SKIPS, 1);
         this.choice(g, x, ry += this.row, w, "Free camera speed", "replay_camera_speed", ReplaySettings.CAMERA_SPEEDS, 1);
         this.toggle(g, x, ry += this.row, w, "Show the playback bar (H)", "replay_bar", true);
         this.toggle(g, x, ry += this.row, w, "Show chat in replays", "replay_chat", true);
         this.toggle(g, x, ry + this.row, w, "Hide your HUD in replays", "replay_hide_hud", true);
      } else {
         this.toggle(g, x, ry, w, "Record when you join", "replay_auto_record", false);
         this.keyChoice(g, x, ry += this.row, w, "Start / stop key", "replay_key", 0, "replay_buffer_key", 3);
         this.choice(g, x, ry += this.row, w, "Stop and save after", "replay_limit", ReplaySettings.LIMITS, 0);
         this.choice(g, x, ry += this.row, w, "Recording sign", "replay_badge", ReplaySettings.CORNERS, 5);
         this.toggle(g, x, ry += this.row, w, "Replay buffer", "replay_buffer", false);
         this.choice(g, x, ry += this.row, w, "Buffer saves the last", "replay_buffer_length", ReplaySettings.BUFFER_LENGTHS, 1);
         this.keyChoice(g, x, ry + this.row, w, "Save buffer key", "replay_buffer_key", 3, "replay_key", 0);
      }
      if (!(this.parent instanceof ReplayListScreen)) {
         ReplayUi.button(g, this.minecraft, this.hits, "Your replays", x + 16, y + h - 32, 90, 22, false, mouseX, mouseY,
            () -> this.minecraft.gui.setScreen(new ReplayListScreen(this)));
      }
      ReplayUi.button(g, this.minecraft, this.hits, "Done", x + w - 16 - 80, y + h - 32, 80, 22, true, mouseX, mouseY, this::onClose);
   }

   private void row(GuiGraphicsExtractor g, int x, int y, int w, String label) {
      g.fill(x + 12, y, x + w - 12, y + 1, ReplayUi.LINE);
      ReplayUi.text(g, this.minecraft, label, x + 16, y + (this.row - 8) / 2, ReplayUi.TEXT);
   }

   private void toggle(GuiGraphicsExtractor g, int x, int y, int w, String label, String key, boolean fallback) {
      this.row(g, x, y, w, label);
      boolean on = ModMenuPrefs.opt(key, fallback);
      ReplayUi.miniSwitch(g, x + w - 16 - 30, y + (this.row - 16) / 2, on);
      this.hits.add(new ReplayUi.Hit(x + w - 16 - 34, y + 1, 38, this.row - 2, () -> ModMenuPrefs.setOpt(key, !on)));
   }

   private void choice(GuiGraphicsExtractor g, int x, int y, int w, String label, String key, String[] options, int fallback) {
      this.row(g, x, y, w, label);
      int at = ReplaySettings.choice(key, options, fallback);
      ReplayUi.button(g, this.minecraft, this.hits, options[at], x + w - 16 - 84, y + 2, 84, this.row - 4, false, this.mx, this.my,
         () -> ModMenuPrefs.setStrPref(key, options[(at + 1) % options.length]));
   }

   /** Skips the key the other action already uses. */
   private void keyChoice(GuiGraphicsExtractor g, int x, int y, int w, String label, String key, int fallback, String otherKey, int otherFallback) {
      this.row(g, x, y, w, label);
      String[] keys = ReplaySettings.KEYS;
      int at = ReplaySettings.choice(key, keys, fallback);
      int taken = ReplaySettings.choice(otherKey, keys, otherFallback);
      int step = (at + 1) % keys.length;
      int next = step != 0 && step == taken ? (step + 1) % keys.length : step;
      ReplayUi.button(g, this.minecraft, this.hits, keys[at], x + w - 16 - 84, y + 2, 84, this.row - 4, false, this.mx, this.my,
         () -> ModMenuPrefs.setStrPref(key, keys[next]));
   }

   @Override
   public boolean mouseClicked(MouseButtonEvent event, boolean doubleClick) {
      if (event.button() == InputConstants.MOUSE_BUTTON_LEFT) {
         for (int i = this.hits.size() - 1; i >= 0; i--) {
            if (this.hits.get(i).has(event.x(), event.y())) {
               ChatKeySounds.uiClick();
               this.hits.get(i).action().run();
               break;
            }
         }
      }
      return true;
   }

   @Override
   public boolean keyPressed(KeyEvent event) {
      if (event.key() == InputConstants.KEY_ESCAPE) {
         this.onClose();
         return true;
      }
      return super.keyPressed(event);
   }

   @Override
   public void onClose() {
      this.minecraft.gui.setScreen(this.parent);
   }
}
