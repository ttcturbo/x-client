package com.xclienthud.replay;

import com.mojang.blaze3d.platform.InputConstants;
import com.xclienthud.ChatKeySounds;
import com.xclienthud.Compat;
import com.xclienthud.XClientHudClient;
import java.nio.file.Files;
import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Date;
import java.util.List;
import java.util.Locale;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.EditBox;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.network.chat.Component;

/** Your replays: play, rename, delete. */
public final class ReplayListScreen extends Screen {
   private static final int ROW = 38;
   private static final SimpleDateFormat DATE = new SimpleDateFormat("MMM d, h:mm a", Locale.ENGLISH);
   private final Screen parent;
   private final List<ReplayUi.Hit> hits = new ArrayList<>();
   private List<ReplayFile.Info> replays = List.of();
   private double scroll;
   private EditBox name;
   private ReplayFile.Info renaming;
   private ReplayFile.Info asking;
   private boolean askingDelete;
   private String note = "";
   private long refreshAt;

   public ReplayListScreen(Screen parent) {
      super(Component.literal("Replays"));
      this.parent = parent;
   }

   @Override
   protected void init() {
      this.refresh();
      this.renaming = null;
      this.name = new EditBox(this.font, 0, 0, 160, 18, Component.literal("Name"));
      this.name.setMaxLength(80);
      this.name.visible = false;
      this.addRenderableWidget(this.name);
   }

   private void refresh() {
      this.replays = ReplayFile.list();
      // A recording stopped a moment ago may still be writing.
      this.refreshAt = System.currentTimeMillis() + 1500L;
   }

   @Override
   public boolean isPauseScreen() {
      return false;
   }

   private int w() {
      return Math.min(this.width - 20, 440);
   }

   private int h() {
      return Math.min(this.height - 20, 300);
   }

   private int listTop() {
      return (this.height - this.h()) / 2 + 42;
   }

   private int listH() {
      return this.h() - 42 - 42;
   }

   @Override
   public void extractRenderState(GuiGraphicsExtractor g, int mx, int my, float partialTick) {
      if (System.currentTimeMillis() > this.refreshAt && this.renaming == null && this.asking == null) {
         this.refresh();
      }
      this.hits.clear();
      g.fill(0, 0, this.width, this.height, 0x66000000);
      int w = this.w();
      int h = this.h();
      int x = (this.width - w) / 2;
      int y = (this.height - h) / 2;
      ReplayUi.window(g, x, y, w, h);
      ReplayUi.title(g, this.minecraft, "Replays", x + 16, y + 16);
      String sub = this.note.isEmpty() ? this.replays.size() + (this.replays.size() == 1 ? " replay" : " replays") : this.note;
      sub = ReplayUi.fit(this.minecraft, sub, w - 120);
      ReplayUi.text(g, this.minecraft, sub, x + w - 16 - ReplayUi.width(this.minecraft, sub), y + 17, ReplayUi.MUTE);

      boolean modal = this.asking != null;
      int lmx = modal ? -1 : mx;
      int lmy = modal ? -1 : my;
      int top = this.listTop();
      int lh = this.listH();
      double max = Math.max(0, this.replays.size() * ROW - lh);
      this.scroll = Math.max(0.0, Math.min(max, this.scroll));
      boolean inList = lmy >= top && lmy < top + lh;
      this.name.visible = false;
      g.enableScissor(x, top, x + w, top + lh);
      if (this.replays.isEmpty()) {
         String empty = "No replays yet. Press Record in the menu while you play.";
         ReplayUi.text(g, this.minecraft, empty, x + (w - ReplayUi.width(this.minecraft, empty)) / 2, top + lh / 2 - 4, ReplayUi.MUTE);
      }
      for (int i = 0; i < this.replays.size(); i++) {
         int ry = top + i * ROW - (int)this.scroll;
         if (ry + ROW > top && ry < top + lh) {
            this.row(g, this.replays.get(i), x + 10, ry, w - 20, inList ? lmx : -1, inList ? lmy : -1);
         }
      }
      g.disableScissor();
      // Buttons half out of the list don't count outside it.
      this.hits.replaceAll(b -> {
         int y0 = Math.max(b.y(), top);
         int y1 = Math.min(b.y() + b.h(), top + lh);
         return new ReplayUi.Hit(b.x(), y0, b.w(), Math.max(0, y1 - y0), b.action());
      });
      if (max > 0.0) {
         int bar = Math.max(20, lh * lh / (this.replays.size() * ROW));
         g.fill(x + w - 6, top + (int)((lh - bar) * this.scroll / max), x + w - 4, top + (int)((lh - bar) * this.scroll / max) + bar, 0x55FFFFFF);
      }

      int by = y + h - 32;
      ReplayUi.button(g, this.minecraft, this.hits, "Settings", x + 14, by, 70, 22, false, lmx, lmy,
         () -> this.minecraft.gui.setScreen(this.parent instanceof ReplaySettingsScreen ? this.parent : new ReplaySettingsScreen(this)));
      ReplayUi.button(g, this.minecraft, this.hits, "Open folder", x + 90, by, 84, 22, false, lmx, lmy, () -> {
         try {
            Compat.open(Files.createDirectories(ReplayFile.folder()));
         } catch (Exception e) {
            XClientHudClient.LOGGER.warn("Could not open the replays folder", e);
         }
      });
      ReplayUi.button(g, this.minecraft, this.hits, "Done", x + w - 14 - 70, by, 70, 22, true, lmx, lmy, this::onClose);
      super.extractRenderState(g, mx, my, partialTick);
      if (modal) {
         this.ask(g, mx, my);
      }
   }

   private void row(GuiGraphicsExtractor g, ReplayFile.Info r, int x, int y, int w, int mx, int my) {
      boolean hover = new ReplayUi.Hit(x, y, w, ROW - 4, null).has(mx, my);
      com.xclienthud.HudChrome.smoothBox(g, x, y, w, ROW - 4, 8.0F, 0.0F, hover ? 0x1CFFFFFF : 0x0EFFFFFF, 0);
      int right = x + w - 6;
      int by = y + 6;
      if (r == this.renaming) {
         ReplayUi.button(g, this.minecraft, this.hits, "Save", right - 46, by, 46, 22, true, mx, my, this::saveName);
         ReplayUi.button(g, this.minecraft, this.hits, "Cancel", right - 46 - 54, by, 50, 22, false, mx, my, () -> this.rename(null));
         this.name.setX(x + 8);
         this.name.setY(y + 8);
         this.name.setWidth(w - 24 - 100);
         this.name.visible = true;
         return;
      }
      ReplayUi.icon(g, this.hits, "replay_delete", right - 22, by, 22, 0xFFFF8A90, mx, my, () -> {
         this.asking = r;
         this.askingDelete = true;
      });
      ReplayUi.icon(g, this.hits, "replay_edit", right - 48, by, 22, ReplayUi.TEXT, mx, my, () -> this.rename(r));
      ReplayUi.button(g, this.minecraft, this.hits, "Play", right - 48 - 50, by, 46, 22, r.playable(), mx, my, () -> this.play(r));
      int room = right - 98 - (x + 10) - 6;
      ReplayUi.text(g, this.minecraft, ReplayUi.fit(this.minecraft, r.name(), room), x + 10, y + 7, r.playable() ? ReplayUi.TEXT : ReplayUi.MUTE);
      String info = r.playable() ? Replay.time(r.ticks()) + "   " + r.server() + "   " + DATE.format(new Date(r.date())) + "   " + size(r.size())
         : "Recorded on Minecraft " + r.version() + ", so it can't play here";
      ReplayUi.text(g, this.minecraft, ReplayUi.fit(this.minecraft, info, room), x + 10, y + 20, ReplayUi.MUTE);
   }

   private static String size(long bytes) {
      return bytes >= 1 << 20 ? String.format(Locale.ENGLISH, "%.1f MB", bytes / 1048576.0) : Math.max(1L, bytes >> 10) + " KB";
   }

   private void play(ReplayFile.Info r) {
      if (!r.playable()) {
         this.note = "That replay needs Minecraft " + r.version() + ".";
      } else if (this.minecraft.level != null) {
         this.asking = r;
         this.askingDelete = false;
      } else {
         ReplayPlayer.open(r, this);
      }
   }

   private void ask(GuiGraphicsExtractor g, int mx, int my) {
      this.hits.clear();
      g.nextStratum();
      g.fill(0, 0, this.width, this.height, 0x88000000);
      int w = Math.min(this.width - 20, 280);
      int x = (this.width - w) / 2;
      int y = (this.height - 92) / 2;
      ReplayUi.window(g, x, y, w, 92);
      ReplayUi.title(g, this.minecraft, this.askingDelete ? "Delete this replay?" : "Leave and watch the replay?", x + 16, y + 16);
      String line = this.askingDelete ? this.asking.name() + " will be gone for good." : "You'll be disconnected from this world.";
      ReplayUi.text(g, this.minecraft, ReplayUi.fit(this.minecraft, line, w - 32), x + 16, y + 34, ReplayUi.MUTE);
      ReplayFile.Info r = this.asking;
      boolean delete = this.askingDelete;
      ReplayUi.button(g, this.minecraft, this.hits, "Cancel", x + w - 16 - 70 - 76, y + 58, 70, 22, false, mx, my, () -> this.asking = null);
      ReplayUi.button(g, this.minecraft, this.hits, delete ? "Delete" : "Watch", x + w - 16 - 70, y + 58, 70, 22, true, mx, my, () -> {
         this.asking = null;
         if (delete) {
            this.delete(r);
         } else {
            ReplayPlayer.open(r, this);
         }
      });
   }

   private void delete(ReplayFile.Info r) {
      try {
         Files.delete(r.path());
         this.note = "Deleted.";
      } catch (Exception e) {
         XClientHudClient.LOGGER.warn("Could not delete {}", r.path(), e);
         this.note = "Couldn't delete it. Is it open somewhere?";
      }
      this.refresh();
   }

   private void rename(ReplayFile.Info r) {
      this.renaming = r;
      this.name.setValue(r == null ? "" : r.name());
      this.name.visible = r != null;
      this.setFocused(r == null ? null : this.name);
      this.name.setFocused(r != null);
   }

   private void saveName() {
      String clean = ReplayFile.cleanName(this.name.getValue());
      ReplayFile.Info r = this.renaming;
      if (r != null && !clean.isEmpty() && !clean.equals(r.name())) {
         try {
            Files.move(r.path(), clean.equalsIgnoreCase(r.name()) ? r.path().resolveSibling(clean + ReplayFile.EXT) : ReplayFile.free(clean));
            this.note = "Renamed.";
         } catch (Exception e) {
            XClientHudClient.LOGGER.warn("Could not rename {}", r.path(), e);
            this.note = "Couldn't rename it.";
         }
      }
      this.rename(null);
      this.refresh();
   }

   @Override
   public boolean mouseClicked(MouseButtonEvent event, boolean doubleClick) {
      if (event.button() == InputConstants.MOUSE_BUTTON_LEFT) {
         for (int i = this.hits.size() - 1; i >= 0; i--) {
            if (this.hits.get(i).has(event.x(), event.y())) {
               ChatKeySounds.uiClick();
               this.hits.get(i).action().run();
               return true;
            }
         }
      }
      return this.asking != null || super.mouseClicked(event, doubleClick);
   }

   @Override
   public boolean mouseScrolled(double x, double y, double dx, double dy) {
      if (this.asking == null) {
         this.scroll -= dy * 20.0;
      }
      return true;
   }

   @Override
   public boolean keyPressed(KeyEvent event) {
      if (event.key() == InputConstants.KEY_ESCAPE) {
         if (this.asking != null) {
            this.asking = null;
         } else if (this.renaming != null) {
            this.rename(null);
         } else {
            this.onClose();
         }
         return true;
      }
      if (this.renaming != null && (event.key() == InputConstants.KEY_RETURN || event.key() == InputConstants.KEY_NUMPADENTER)) {
         this.saveName();
         return true;
      }
      return super.keyPressed(event);
   }

   @Override
   public void onClose() {
      this.minecraft.gui.setScreen(this.parent);
   }
}
