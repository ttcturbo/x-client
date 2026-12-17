package com.xclienthud.replay;

import com.xclienthud.mixin.BossEventsAccessor;
import com.xclienthud.HudChrome;
import com.xclienthud.MenuIcons;
import com.xclienthud.ModMenuPrefs;
import java.util.List;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.FontDescription;
import net.minecraft.network.chat.Style;
import net.minecraft.resources.Identifier;

/** Drawing shared by the replay screens and HUD, in the mod menu's style. */
final class ReplayUi {
   static final int TEXT = 0xFFF2F2F5;
   static final int MUTE = 0xFF9A9AA6;
   static final int LINE = 0x14FFFFFF;
   static final int RED = 0xFFFF4A55;
   static final Style FONT = Style.EMPTY.withFont(new FontDescription.Resource(Identifier.fromNamespaceAndPath("xclienthud", "menu")));
   static final Style TITLE = Style.EMPTY.withFont(new FontDescription.Resource(Identifier.fromNamespaceAndPath("xclienthud", "menu_title")));

   private ReplayUi() {
   }

   /** Something to click: later ones win. */
   record Hit(int x, int y, int w, int h, Runnable action) {
      boolean has(double mx, double my) {
         return mx >= this.x && my >= this.y && mx < this.x + this.w && my < this.y + this.h;
      }
   }

   static Component styled(String s) {
      return Component.literal(s).withStyle(FONT);
   }

   static int width(Minecraft mc, String s) {
      return mc.font.width(styled(s));
   }

   static void text(GuiGraphicsExtractor g, Minecraft mc, String s, int x, int y, int color) {
      g.text(mc.font, styled(s), x, y, color, false);
   }

   static void title(GuiGraphicsExtractor g, Minecraft mc, String s, int x, int y) {
      g.text(mc.font, Component.literal(s).withStyle(TITLE), x, y, TEXT, false);
   }

   static String fit(Minecraft mc, String s, int max) {
      if (width(mc, s) <= max) {
         return s;
      }
      int n = s.length();
      while (n > 0 && width(mc, s.substring(0, n) + "...") > max) {
         n--;
      }
      return s.substring(0, n) + "...";
   }

   static int onAccent() {
      int a = ModMenuPrefs.accentArgb();
      float l = ((a >> 16 & 0xFF) * 0.299F + (a >> 8 & 0xFF) * 0.587F + (a & 0xFF) * 0.114F) / 255.0F;
      return l > 0.6F ? 0xFF101014 : 0xFFFFFFFF;
   }

   static void window(GuiGraphicsExtractor g, int x, int y, int w, int h) {
      HudChrome.smoothBox(g, x - 2, y + 4, w + 4, h + 4, 14.0F, 0.0F, 0x66000000, 0);
      HudChrome.smoothBox(g, x, y, w, h, 12.0F, 0.5F, 0xF2101014, 0x1FFFFFFF);
   }

   /** A text button. Returns true while the mouse is on it. */
   static boolean button(GuiGraphicsExtractor g, Minecraft mc, List<Hit> hits, String label, int x, int y, int w, int h, boolean main, int mx, int my, Runnable action) {
      Hit hit = new Hit(x, y, w, h, action);
      boolean hover = hit.has(mx, my);
      HudChrome.smoothBox(g, x, y, w, h, 7.0F, 0.0F, main ? HudChrome.accentFill(hover ? 1.0F : 0.85F) : hover ? 0x2EFFFFFF : 0x17FFFFFF, 0);
      text(g, mc, label, x + (w - width(mc, label)) / 2, y + h / 2 - 4, main ? onAccent() : TEXT);
      hits.add(hit);
      return hover;
   }

   static boolean icon(GuiGraphicsExtractor g, List<Hit> hits, String icon, int x, int y, int size, int color, int mx, int my, Runnable action) {
      Hit hit = new Hit(x, y, size, size, action);
      boolean hover = hit.has(mx, my);
      HudChrome.smoothBox(g, x, y, size, size, 7.0F, 0.0F, hover ? 0x2EFFFFFF : 0x17FFFFFF, 0);
      MenuIcons.draw(g, icon, x + (size - 12) / 2, y + (size - 12) / 2, 12, color);
      if (hits != null) {
         hits.add(hit);
      }
      return hover;
   }

   static void miniSwitch(GuiGraphicsExtractor g, int x, int y, boolean on) {
      HudChrome.smoothBox(g, x, y, 30, 16, 8.0F, 0.0F, on ? HudChrome.accentFill(0.95F) : 0xFF3A3A44, 0);
      HudChrome.smoothBox(g, on ? x + 16 : x + 2, y + 2, 12, 12, 6.0F, 0.0F, on && onAccent() == 0xFF101014 ? 0xFF101014 : 0xFFFFFFFF, 0);
   }

   /** The small "recording" sign. */
   static void badge(GuiGraphicsExtractor g, Minecraft mc) {
      int corner = ReplaySettings.badgeCorner();
      if (corner == 0) {
         return;
      }
      boolean paused = ReplayRecorder.paused();
      String s = paused ? "Paused " + Replay.recordingTime() : Replay.recordingTime();
      int w = 24 + width(mc, s);
      int x = corner % 2 == 1 ? 6 : g.guiWidth() - w - 6;
      int y = corner <= 2 ? 6 : g.guiHeight() - 24;
      if (corner == 5) {
         // Top middle, under any boss bars (they stop at a third of the screen).
         int bars = ((BossEventsAccessor)mc.gui.hud.getBossOverlay()).xclienthud$events().size();
         x = (g.guiWidth() - w) / 2;
         y = Math.min(6 + bars * 19, g.guiHeight() / 3 + 12);
      }
      HudChrome.smoothBox(g, x, y, w, 18, 7.0F, 0.0F, 0xB0101014, 0);
      MenuIcons.draw(g, "replay_record", x + 6, y + 5, 8, paused ? MUTE : System.currentTimeMillis() / 700L % 2L == 0L ? RED : 0xFF8A2A32);
      text(g, mc, s, x + 18, y + 5, TEXT);
   }

   // ------------------------------------------------------------- playback bar

   static int barX(int guiW) {
      return (guiW - barW(guiW)) / 2;
   }

   static int barW(int guiW) {
      return Math.min(guiW - 16, 420);
   }

   /** Where a click on the timeline lands, in ticks. */
   static int timelineTick(int guiW, double mx) {
      int x = barX(guiW) + 12;
      int w = barW(guiW) - 24;
      double f = Math.max(0.0, Math.min(1.0, (mx - x) / w));
      return (int)Math.round(f * ReplayPlayer.info().ticks());
   }

   /** hits = null when the mouse belongs to the camera. drag = a timeline position being dragged to, or -1. */
   static void bar(GuiGraphicsExtractor g, Minecraft mc, int mx, int my, List<Hit> hits, int drag) {
      ReplayFile.Info info = ReplayPlayer.info();
      boolean open = hits != null;
      if (ReplayPlayer.barHidden && !open && !ReplayPlayer.seeking()) {
         return;
      }
      int w = barW(g.guiWidth());
      int x = barX(g.guiWidth());
      int h = 56;
      int y = g.guiHeight() - h - 8;
      HudChrome.smoothBox(g, x, y, w, h, 10.0F, 0.5F, open ? 0xF0101014 : 0xB8101014, 0x1FFFFFFF);

      int at = drag >= 0 ? drag : ReplayPlayer.tick();
      float f = Math.min(1.0F, at / (float)Math.max(1, info.ticks()));
      int lx = x + 12;
      int lw = w - 24;
      HudChrome.smoothBox(g, lx, y + 10, lw, 4, 2.0F, 0.0F, 0x33FFFFFF, 0);
      HudChrome.smoothBox(g, lx, y + 10, Math.max(4, Math.round(lw * f)), 4, 2.0F, 0.0F, HudChrome.accentFill(1.0F), 0);
      HudChrome.smoothBox(g, lx + Math.round(lw * f) - 4, y + 8, 8, 8, 4.0F, 0.0F, 0xFFFFFFFF, 0);

      int by = y + 26;
      int bx = x + 10;
      int size = 22;
      int color = open ? TEXT : 0xFFC8C8D0;
      icon(g, hits, "replay_back", bx, by, size, color, mx, my, () -> ReplayPlayer.skip(-ReplaySettings.skipSeconds()));
      icon(g, hits, ReplayPlayer.paused() ? "replay_play" : "replay_pause", bx += size + 3, by, size, color, mx, my, ReplayPlayer::togglePause);
      icon(g, hits, "replay_forward", bx += size + 3, by, size, color, mx, my, () -> ReplayPlayer.skip(ReplaySettings.skipSeconds()));
      bx += size + 8;
      String time = Replay.time(at) + " / " + Replay.time(info.ticks());
      text(g, mc, time, bx, by + 7, TEXT);
      bx += width(mc, time) + 8;

      int right = x + w - 10;
      if (ReplayPlayer.seeking() && drag < 0) {
         String s = "Loading " + Math.round(ReplayPlayer.seekProgress() * 100.0F) + "%";
         text(g, mc, s, right - width(mc, s), by + 7, MUTE);
         return;
      }
      String speed = trim(ReplayPlayer.speed()) + "x";
      String view = ReplaySettings.VIEWS[ReplayPlayer.view()];
      if (!open) {
         String hint = fit(mc, speed + "   " + view + "   Esc: controls", right - bx);
         text(g, mc, hint, right - width(mc, hint), by + 7, MUTE);
         return;
      }
      int exitW = 38;
      button(g, mc, hits, "Exit", right - exitW, by, exitW, size, false, mx, my, ReplayPlayer::exit);
      right -= exitW + 4;
      int viewW = 76;
      button(g, mc, hits, view, right - viewW, by, viewW, size, false, mx, my, ReplayPlayer::nextView);
      right -= viewW + 4;
      int speedW = 36;
      button(g, mc, hits, speed, right - speedW, by, speedW, size, false, mx, my, ReplayPlayer::cycleSpeed);
      right -= speedW + 4;
      String who = ReplayPlayer.targetName();
      int room = right - bx;
      if (room >= 40) {
         int whoW = Math.min(room, 92);
         button(g, mc, hits, fit(mc, who.isEmpty() ? "Players" : who, whoW - 10), right - whoW, by, whoW, size, false, mx, my, ReplayPlayer::nextPlayer);
      }
   }

   private static String trim(double v) {
      return v == Math.rint(v) ? String.valueOf((int)v) : String.valueOf(v);
   }
}
