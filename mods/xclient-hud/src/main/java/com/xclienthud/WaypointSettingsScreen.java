package com.xclienthud;

import com.mojang.blaze3d.platform.InputConstants;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.CharacterEvent;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.FontDescription;
import net.minecraft.network.chat.Style;
import net.minecraft.network.chat.FontDescription.Resource;
import net.minecraft.resources.Identifier;
import org.joml.Matrix3x2fStack;

/**
 * Waypoints page of the mod menu, same layout as {@link ModMenuScreen}: sidebar on the left,
 * content on the right. "My Waypoints" lists every waypoint with an editor for the selected one
 * (name, color, icon, track, hide, move, delete); "Display" holds the global options.
 */
public final class WaypointSettingsScreen extends Screen {
   private static final int MENU_W = 800;
   private static final int MENU_H = 450;
   private static final int HEADER_H = 34;
   private static final int SIDE_W = 148;
   private static final int PAD = 10;
   private static final int FOOTER_H = 18;
   private static final int ROW_H = 32;

   private static final int PANEL = 0xFF131317;
   private static final int HEADER = 0xFF0C0C0F;
   private static final int SIDE = 0xFF0F0F13;
   private static final int LINE = 0x1CFFFFFF;
   private static final int TILE = 0xFF1B1B21;
   private static final int TILE_HOVER = 0xFF23232B;
   private static final int WELL = 0xFF0A0A0D;
   private static final int TEXT = 0xFFF4F4F7;
   private static final int MUTE = 0xFF8E8E9A;
   private static final int DIM = 0xFF5C5C67;
   private static final int NEUTRAL = 0xFF2A2A33;
   private static final int NEUTRAL_HOVER = 0xFF363641;
   private static final int SOFT_HOVER = 0x12FFFFFF;
   private static final int DANGER = 0xFFAE323A;
   private static final int DANGER_HOVER = 0xFFC93D46;
   private static final FontDescription MENU_FONT = new Resource(Identifier.fromNamespaceAndPath("xclienthud", "hud"));

   private static boolean lastDisplay;
   private static boolean lastDeaths;

   private final Screen parent;
   private boolean display;
   /** List page shows death markers instead of your own waypoints. */
   private boolean deaths;
   private String selectedId;
   private boolean editing;
   private String editBuf = "";
   private boolean rebinding;
   private String confirmDeleteId;
   private long confirmUntil;
   private String toast = "";
   private long toastUntil;
   private String hoverDesc;
   private int listScroll;
   private int optScroll;
   private int maxScroll;
   private final int[] scrollArea = new int[4];
   private boolean scrollIsList;
   private final int[] fieldRect = new int[4];

   private float ui = 1.0F;
   private int menuX;
   private int menuY;
   private int menuW;
   private int menuH;
   private int mx;
   private int my;
   private int clipX0 = Integer.MIN_VALUE;
   private int clipY0 = Integer.MIN_VALUE;
   private int clipX1 = Integer.MAX_VALUE;
   private int clipY1 = Integer.MAX_VALUE;
   private final List<Click> clicks = new ArrayList<>();

   public WaypointSettingsScreen(Screen parent) {
      this(parent, lastDisplay);
      this.deaths = !lastDisplay && lastDeaths;
   }

   public WaypointSettingsScreen(Screen parent, boolean display) {
      super(Component.literal("Waypoints"));
      this.parent = parent;
      this.display = display;
   }

   /** Opens straight on the Deaths page. */
   public static WaypointSettingsScreen deathsPage(Screen parent) {
      WaypointSettingsScreen s = new WaypointSettingsScreen(parent, false);
      s.deaths = true;
      return s;
   }

   public boolean isPauseScreen() {
      return false;
   }

   protected void init() {
      Compat.textInput(this.minecraft, this, true);
      this.layout();
   }

   public void removed() {
      Compat.textInput(this.minecraft, this, false);
      super.removed();
   }

   public void tick() {
      WaypointStore.tick();
      ModMenuPrefs.tick();
   }

   private void layout() {
      float fit = Math.max(1.0F, Math.min((this.width - 24) / 420.0F, (this.height - 24) / 240.0F));
      this.ui = Math.min((float)ModMenuPrefs.menuScale(), fit);
      this.menuW = Math.min(Math.min(MENU_W, this.width - 24), Math.round((this.width - 24) / this.ui));
      this.menuH = Math.min(Math.min(MENU_H, this.height - 24), Math.round((this.height - 24) / this.ui));
      this.menuX = Math.round((this.width / this.ui - this.menuW) / 2.0F);
      this.menuY = Math.round((this.height / this.ui - this.menuH) / 2.0F);
   }

   private static int bg(int color) {
      float a = ((color >>> 24) / 255.0F) * (float)ModMenuPrefs.menuOpacity();
      return HudChrome.withAlpha(color, a);
   }

   // ---------------------------------------------------------------- render

   public void extractRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick) {
      this.extractTransparentBackground(g);
      this.layout();
      this.clicks.clear();
      this.hoverDesc = null;
      this.mx = (int)Math.floor(mouseX / this.ui);
      this.my = (int)Math.floor(mouseY / this.ui);
      this.maxScroll = 0;
      this.scrollArea[2] = 0;
      this.fieldRect[2] = 0;
      g.fill(0, 0, this.width, this.height, 0x80000000);
      Matrix3x2fStack pose = g.pose();
      pose.pushMatrix();
      pose.scale(this.ui, this.ui);
      HudChrome.roundFill(g, this.menuX + 2, this.menuY + 5, this.menuW, this.menuH, 8, 0x70000000);
      HudChrome.roundPanel(g, this.menuX, this.menuY, this.menuW, this.menuH, 7, bg(PANEL), LINE);
      HudChrome.roundFill(g, this.menuX + 1, this.menuY + 1, SIDE_W, this.menuH - 2, 6, bg(SIDE));
      g.fill(this.menuX + 1 + SIDE_W, this.menuY + HEADER_H + 1, this.menuX + 2 + SIDE_W, this.menuY + this.menuH - 1, LINE);
      this.drawHeader(g);
      this.drawSidebar(g);
      if (this.display) {
         this.drawDisplay(g);
      } else {
         this.drawList(g);
      }

      this.drawFooter(g);
      pose.popMatrix();
   }

   private void drawHeader(GuiGraphicsExtractor g) {
      int x = this.menuX + 1;
      int y = this.menuY + 1;
      int w = this.menuW - 2;
      HudChrome.roundFill(g, x, y, w, HEADER_H, 6, bg(HEADER));
      g.fill(x, y + HEADER_H - 6, x + w, y + HEADER_H, bg(HEADER));
      g.fill(x, y + HEADER_H, x + w, y + HEADER_H + 1, LINE);
      boolean backHover = this.click(x + 8, y + 7, 56, 20, this::goBack);
      HudChrome.roundFill(g, x + 8, y + 7, 56, 20, 4, backHover ? NEUTRAL_HOVER : NEUTRAL);
      this.centered(g, "< BACK", x + 36, y + 13, TEXT);
      MenuIcons.draw(g, "tab_waypoints", x + 74, y + 10, 14);
      this.text(g, "WAYPOINTS", x + 94, y + 13, TEXT);
      int cs = 20;
      int cxp = x + w - cs - 8;
      int cyp = y + (HEADER_H - cs) / 2;
      boolean hover = this.click(cxp, cyp, cs, cs, this::onClose);
      HudChrome.circle(g, cxp, cyp, cs, hover ? 0xCCD4404A : NEUTRAL);
      MenuIcons.draw(g, "close", cxp + 3, cyp + 3, 14);
   }

   private void drawSidebar(GuiGraphicsExtractor g) {
      int sx = this.menuX + 1;
      int sy = this.menuY + HEADER_H + 2;
      int sh = this.menuY + this.menuH - 1 - sy;
      this.text(g, "PAGES", sx + 12, sy + 10, DIM);
      int cy = sy + 22;
      long deathCount = WaypointStore.all().stream().filter(w -> w.death).count();
      long mineCount = WaypointStore.all().size() - deathCount;
      cy = this.sideTab(g, sx, cy, "tab_waypoints", "My Waypoints", String.valueOf(mineCount), !this.display && !this.deaths, () -> this.setPage(false, false));
      cy = this.sideTab(g, sx, cy, "death_waypoints", "Deaths", String.valueOf(deathCount), !this.display && this.deaths, () -> this.setPage(false, true));
      this.sideTab(g, sx, cy, "gear", "Display", "", this.display, () -> this.setPage(true, false));

      // Quick-add key + add button at the bottom.
      int bx = sx + 8;
      int bw = SIDE_W - 16;
      int ay = sy + sh - 8 - 24;
      int ky = ay - 8 - 34;
      this.text(g, "QUICK ADD KEY", sx + 12, ky, DIM);
      String chip = this.rebinding ? "Press a key..." : MenuKeyCodes.label(WaypointStore.addKeycode());
      boolean keyHover = this.click(bx, ky + 12, bw, 20, () -> {
         this.rebinding = !this.rebinding;
         this.setToast(this.rebinding ? "Press a key. Esc cancels." : "Key unchanged.");
      });
      HudChrome.roundPanel(g, bx, ky + 12, bw, 20, 4, bg(WELL), this.rebinding ? HudChrome.accentFill(0.8F) : (keyHover ? 0x30FFFFFF : LINE));
      this.centered(g, chip, bx + bw / 2, ky + 18, this.rebinding ? HudChrome.accentBright(1.0F) : TEXT);
      if (keyHover) {
         this.hoverDesc = "Press this key in-game to drop a waypoint where you stand";
      }

      boolean addHover = this.click(bx, ay, bw, 24, this::addHere);
      HudChrome.roundFill(g, bx, ay, bw, 24, 4, HudChrome.accentFill(addHover ? 1.0F : 0.8F));
      this.centered(g, "+ ADD WHERE I STAND", bx + bw / 2, ay + 8, TEXT);
   }

   private int sideTab(GuiGraphicsExtractor g, int sx, int cy, String icon, String label, String count, boolean on, Runnable action) {
      boolean hover = this.click(sx + 6, cy, SIDE_W - 12, 22, action);
      if (on) {
         HudChrome.roundFill(g, sx + 6, cy, SIDE_W - 12, 22, 4, HudChrome.accentFill(0.16F));
         g.fill(sx + 6, cy + 5, sx + 8, cy + 17, HudChrome.accentFill(1.0F));
      } else if (hover) {
         HudChrome.roundFill(g, sx + 6, cy, SIDE_W - 12, 22, 4, SOFT_HOVER);
      }

      MenuIcons.draw(g, icon, sx + 13, cy + 4, 14);
      this.text(g, label, sx + 33, cy + 7, on ? TEXT : (hover ? 0xFFC8C8D2 : MUTE));
      if (!count.isEmpty()) {
         this.text(g, count, sx + SIDE_W - 14 - this.textW(count), cy + 7, DIM);
      }

      return cy + 24;
   }

   private void drawFooter(GuiGraphicsExtractor g) {
      int x = this.menuX + SIDE_W + PAD + 2;
      int y = this.menuY + this.menuH - FOOTER_H + 4;
      int max = this.menuX + this.menuW - PAD - x;
      String t = this.activeToast();
      if (!t.isEmpty()) {
         this.text(g, this.fit(t, max), x, y, HudChrome.accentBright(1.0F));
      } else if (this.hoverDesc != null) {
         this.text(g, this.fit(this.hoverDesc, max), x, y, MUTE);
      } else {
         this.text(g, this.fit("Esc goes back  -  " + MenuKeyCodes.label(WaypointStore.addKeycode()) + " in-game adds a waypoint", max), x, y, DIM);
      }
   }

   // ------------------------------------------------------------ list + editor

   private List<Waypoint> sorted() {
      Minecraft mc = this.minecraft;
      String dim = WaypointStore.dimensionId(mc);
      LocalPlayer p = mc != null ? mc.player : null;
      List<Waypoint> out = new ArrayList<>();
      for (Waypoint w : WaypointStore.all()) {
         if (w.death == this.deaths) {
            out.add(w);
         }
      }

      if (this.deaths) {
         // Newest death first.
         out.sort((a, b) -> Long.compare(b.createdAt, a.createdAt));
         return out;
      }

      out.sort((a, b) -> {
         boolean ah = dim.equals(a.dimension);
         boolean bh = dim.equals(b.dimension);
         if (ah != bh) {
            return ah ? -1 : 1;
         }

         if (p != null && ah) {
            return Double.compare(a.distanceTo(p.getX(), p.getY(), p.getZ()), b.distanceTo(p.getX(), p.getY(), p.getZ()));
         }

         return Long.compare(b.createdAt, a.createdAt);
      });
      return out;
   }

   private void drawList(GuiGraphicsExtractor g) {
      int top = this.menuY + HEADER_H + 2 + PAD - 2;
      int x = this.menuX + SIDE_W + 2 + PAD;
      int w = this.menuX + this.menuW - PAD - 4 - x;
      int bottom = this.menuY + this.menuH - FOOTER_H;
      List<Waypoint> list = this.sorted();
      this.text(g, this.deaths ? "Deaths" : "My Waypoints", x, top + 2, TEXT);
      String noun = this.deaths ? "death" : "waypoint";
      String right = list.size() == 1 ? "1 " + noun : list.size() + " " + noun + "s";
      this.text(g, right, x + w - this.textW(right), top + 2, MUTE);
      int gy = top + 18;
      if (this.deaths) {
         // Deaths are always saved; the Death Waypoint switch only decides whether they're drawn in the world.
         boolean shown = ModMenuPrefs.on("death_waypoints");
         String note = shown
            ? "Shown in the world. Keeps your last " + WaypointStore.deathKeep() + "."
            : "Death Waypoint is off: not drawn in the world, but still saved here. Track one to find it.";
         this.text(g, this.fit(note, w), x, gy, shown ? MUTE : HudChrome.accentBright(1.0F));
         gy += 14;
      }

      int gh = bottom - gy;
      if (list.isEmpty()) {
         MenuIcons.draw(g, this.deaths ? "death_waypoints" : "waypoints", x + w / 2 - 16, gy + gh / 2 - 44, 32);
         if (this.deaths) {
            this.centered(g, "No deaths saved", x + w / 2, gy + gh / 2 - 4, TEXT);
            this.centered(g, "Where you die gets saved here automatically.", x + w / 2, gy + gh / 2 + 10, MUTE);
         } else {
            this.centered(g, "No waypoints yet", x + w / 2, gy + gh / 2 - 4, TEXT);
            this.centered(g, "Press " + MenuKeyCodes.label(WaypointStore.addKeycode()) + " in-game, or hit Add where I stand.", x + w / 2, gy + gh / 2 + 10, MUTE);
         }
         return;
      }

      Waypoint sel = WaypointStore.byId(this.selectedId);
      if (sel == null || sel.death != this.deaths) {
         sel = list.get(0);
         this.selectedId = sel.id;
         this.editing = false;
      }

      int listW = Math.min(230, Math.max(150, w * 2 / 5));
      // list
      this.setScrollArea(x, gy, listW, gh, list.size() * (ROW_H + 4) - 4, true);
      this.clip(g, x, gy, listW, gh);
      for (int i = 0; i < list.size(); i++) {
         int ry = gy + i * (ROW_H + 4) - this.listScroll;
         if (ry + ROW_H >= gy && ry <= gy + gh) {
            this.drawListRow(g, list.get(i), x, ry, listW);
         }
      }

      this.unclip(g);
      this.drawScrollbar(g, x + listW + 2, gy, gh, this.listScroll);
      this.drawEditor(g, sel, x + listW + 10, gy, w - listW - 10, gh);
   }

   private void drawListRow(GuiGraphicsExtractor g, Waypoint w, int x, int y, int rw) {
      boolean sel = w.id.equals(this.selectedId);
      boolean hover = this.click(x, y, rw, ROW_H, () -> this.select(w.id));
      HudChrome.roundPanel(g, x, y, rw, ROW_H, 5, hover || sel ? bg(TILE_HOVER) : bg(TILE), sel ? HudChrome.accentFill(0.7F) : (hover ? HudChrome.accentFill(0.4F) : LINE));
      int col = w.argb() & 0xFFFFFF;
      HudChrome.circle(g, x + 6, y + 6, 20, HudChrome.withAlpha(col, w.hidden ? 0.4F : 1.0F));
      HudChrome.circle(g, x + 7, y + 7, 18, 0xFF101014);
      WaypointIcons.draw(g, w.icon, x + 16, y + 16, 2, HudChrome.withAlpha(col, w.hidden ? 0.5F : 1.0F));
      boolean tracked = w.id.equals(WaypointStore.trackedId);
      int nameMax = rw - 40 - (tracked ? 18 : 0);
      this.text(g, this.fit(w.name, nameMax), x + 32, y + 7, w.hidden ? MUTE : TEXT);
      if (tracked) {
         MenuIcons.draw(g, "tab_waypoints", x + rw - 18, y + 5, 12);
      }

      this.text(g, this.fit(this.subtitle(w), rw - 40), x + 32, y + 19, w.hidden ? DIM : MUTE);
   }

   private String subtitle(Waypoint w) {
      Minecraft mc = this.minecraft;
      String dim = WaypointStore.dimensionId(mc);
      StringBuilder sb = new StringBuilder();
      if (mc != null && mc.player != null && dim.equals(w.dimension)) {
         sb.append(w.distanceLabel(mc.player.getX(), mc.player.getY(), mc.player.getZ())).append(" away");
      } else {
         sb.append("In the ").append(dimName(w.dimension));
      }

      if (w.hidden) {
         sb.append(" - hidden");
      } else if (w.death) {
         sb.append(" - death");
      }

      return sb.toString();
   }

   private void drawEditor(GuiGraphicsExtractor g, Waypoint w, int x, int y, int ew, int eh) {
      HudChrome.roundPanel(g, x, y, ew, eh, 6, bg(TILE), LINE);
      int col = w.argb() & 0xFFFFFF;
      int ix = x + 12;
      int iy = y + 12;
      // Big badge + name field.
      HudChrome.circle(g, ix, iy, 34, col | 0xFF000000);
      HudChrome.circle(g, ix + 2, iy + 2, 30, 0xFF101014);
      WaypointIcons.draw(g, w.icon, ix + 17, iy + 17, 3, col | 0xFF000000);
      int fx = ix + 44;
      int fw = x + ew - 12 - fx;
      boolean canRename = !w.death;
      this.fieldRect[0] = fx;
      this.fieldRect[1] = iy;
      this.fieldRect[2] = fw;
      this.fieldRect[3] = 20;
      boolean fieldHover = this.click(fx, iy, fw, 20, () -> {
         if (this.editing) {
            return;
         }

         if (canRename) {
            this.editing = true;
            this.editBuf = w.name;
         } else {
            this.setToast("Death waypoints name themselves.");
         }
      });
      HudChrome.roundPanel(g, fx, iy, fw, 20, 4, bg(WELL), this.editing ? HudChrome.accentFill(0.8F) : (fieldHover && canRename ? 0x30FFFFFF : LINE));
      if (this.editing) {
         boolean caret = System.currentTimeMillis() / 500L % 2L == 0L;
         this.text(g, this.fitTail(this.editBuf, fw - 14) + (caret ? "_" : ""), fx + 6, iy + 6, TEXT);
      } else {
         this.text(g, this.fit(w.name, fw - 12), fx + 6, iy + 6, TEXT);
         if (fieldHover && canRename) {
            this.hoverDesc = "Click to rename. Enter saves, Esc cancels";
         }
      }

      this.text(g, this.fit(w.coordsLabel() + "  -  " + dimName(w.dimension), fw), fx, iy + 26, MUTE);

      // Colors.
      int cy = iy + 46;
      this.text(g, "COLOR", ix, cy, DIM);
      cy += 12;
      int sw = 18;
      int gap = 5;
      int perRow = Math.max(1, (ew - 24 + gap) / (sw + gap));
      String cur = Waypoint.normalizeColor(w.color);
      String[] colors = WaypointStore.COLOR_PRESETS;
      for (int i = 0; i < colors.length; i++) {
         int cx = ix + i % perRow * (sw + gap);
         int ry = cy + i / perRow * (sw + gap);
         String c = colors[i];
         boolean on = c.equalsIgnoreCase(cur);
         boolean hov = this.click(cx, ry, sw, sw, () -> WaypointStore.setColor(w.id, c));
         int argb = ModMenuPrefs.resolveColor(c) | 0xFF000000;
         if (on || hov) {
            HudChrome.roundFill(g, cx - 2, ry - 2, sw + 4, sw + 4, 5, on ? 0xFFFFFFFF : 0x60FFFFFF);
         }

         HudChrome.roundFill(g, cx, ry, sw, sw, 4, argb);
      }

      cy += ((colors.length + perRow - 1) / perRow) * (sw + gap) + 4;

      // Icons.
      this.text(g, "ICON", ix, cy, DIM);
      cy += 12;
      int is = 22;
      int iconsPerRow = Math.max(1, (ew - 24 + gap) / (is + gap));
      for (int i = 0; i < WaypointIcons.IDS.length; i++) {
         int cx = ix + i % iconsPerRow * (is + gap);
         int ry = cy + i / iconsPerRow * (is + gap);
         String id = WaypointIcons.IDS[i];
         String nm = WaypointIcons.NAMES[i];
         boolean on = id.equals(w.icon);
         boolean hov = this.click(cx, ry, is, is, () -> WaypointStore.setIcon(w.id, id));
         if (hov) {
            this.hoverDesc = nm;
         }

         HudChrome.roundPanel(g, cx, ry, is, is, 4, on ? HudChrome.accentFill(0.25F) : bg(WELL), on ? HudChrome.accentFill(0.9F) : (hov ? 0x40FFFFFF : LINE));
         WaypointIcons.draw(g, id, cx + is / 2, ry + is / 2, 2, on ? (col | 0xFF000000) : 0xFFC8C8D2);
      }

      cy += ((WaypointIcons.IDS.length + iconsPerRow - 1) / iconsPerRow) * (is + gap) + 6;

      // Actions.
      int by = Math.max(cy, y + eh - 12 - 20 - 26);
      int bw = (ew - 24 - 6 * 3) / 4;
      boolean tracked = w.id.equals(WaypointStore.trackedId);
      this.button(g, ix, by, bw, tracked ? "TRACKING" : "TRACK", tracked, false,
         tracked ? "The guide follows this one. Click to go back to the closest" : "Make the guide point to this waypoint", () -> {
            WaypointStore.setTracked(tracked ? "" : w.id);
            this.setToast(tracked ? "Guide follows the closest waypoint again." : "Guide now points to " + w.name + ".");
         });
      this.button(g, ix + (bw + 6), by, bw, w.hidden ? "SHOW" : "HIDE", w.hidden, false,
         w.hidden ? "Show it in the world again" : "Keep it saved but stop drawing it", () -> WaypointStore.setHidden(w.id, !w.hidden));
      this.button(g, ix + (bw + 6) * 2, by, bw, "MOVE HERE", false, false, "Move this waypoint to where you're standing", () -> {
         Minecraft mc = this.minecraft;
         if (mc != null && mc.player != null) {
            WaypointStore.moveTo(w.id, mc.player.getX(), mc.player.getY(), mc.player.getZ(), WaypointStore.dimensionId(mc));
            this.setToast("Moved " + w.name + " to you.");
         }
      });
      boolean confirming = w.id.equals(this.confirmDeleteId) && System.currentTimeMillis() < this.confirmUntil;
      this.button(g, ix + (bw + 6) * 3, by, bw, confirming ? "SURE?" : "DELETE", false, true, "Delete for good", () -> {
         if (w.id.equals(this.confirmDeleteId) && System.currentTimeMillis() < this.confirmUntil) {
            WaypointStore.delete(w.id);
            this.selectedId = null;
            this.confirmDeleteId = null;
            this.setToast("Deleted " + w.name + ".");
         } else {
            this.confirmDeleteId = w.id;
            this.confirmUntil = System.currentTimeMillis() + 3000L;
            this.setToast("Click again to delete " + w.name + ".");
         }
      });

      Minecraft mc = this.minecraft;
      if (mc != null && mc.player != null) {
         String info = WaypointStore.dimensionId(mc).equals(w.dimension)
            ? "You're at " + (int)Math.floor(mc.player.getX()) + ", " + (int)Math.floor(mc.player.getY()) + ", " + (int)Math.floor(mc.player.getZ())
               + "  -  " + w.distanceLabel(mc.player.getX(), mc.player.getY(), mc.player.getZ()) + " from here"
            : "This one is in the " + dimName(w.dimension) + ". You're in the " + dimName(WaypointStore.dimensionId(mc)) + ".";
         this.text(g, this.fit(info, ew - 24), ix, by + 26, MUTE);
      }
   }

   private void button(GuiGraphicsExtractor g, int x, int y, int w, String label, boolean active, boolean danger, String desc, Runnable action) {
      boolean hover = this.click(x, y, w, 20, action);
      int fill;
      if (danger) {
         fill = hover ? DANGER_HOVER : DANGER;
      } else if (active) {
         fill = HudChrome.accentFill(hover ? 1.0F : 0.85F);
      } else {
         fill = hover ? NEUTRAL_HOVER : NEUTRAL;
      }

      HudChrome.roundFill(g, x, y, w, 20, 3, fill);
      this.centered(g, this.fit(label, w - 6), x + w / 2, y + 6, TEXT);
      if (hover) {
         this.hoverDesc = desc;
      }
   }

   // --------------------------------------------------------------- display

   private void drawDisplay(GuiGraphicsExtractor g) {
      int top = this.menuY + HEADER_H + 2 + PAD;
      int bottom = this.menuY + this.menuH - FOOTER_H;
      int areaX = this.menuX + SIDE_W + 2 + PAD;
      int areaW = this.menuX + this.menuW - PAD - 8 - areaX;
      int w = Math.min(520, areaW);
      int x = areaX + (areaW - w) / 2;
      int h = bottom - top;
      int contentH = 4 * 16 + 18 * 42 + 4;
      this.setScrollArea(x, top, w, h, contentH, false);
      this.clip(g, x, top, w, h);
      int y = top - this.optScroll;

      y = this.section(g, "IN THE WORLD", x, y);
      y = this.toggleRow(g, x, y, w, "beam", "Beam", "Light beam going up from the spot so you can see it from far away");
      y = this.toggleRow(g, x, y, w, "icon", "Icon", "Round icon badge right on the spot");
      y = this.toggleRow(g, x, y, w, "name", "Name", "Waypoint name above the marker");
      y = this.toggleRow(g, x, y, w, "distance", "Distance", "How far away it is, and how far up or down");
      y = this.toggleRow(g, x, y, w, "coords", "Coordinates", "X Y Z under the name");
      y = this.toggleRow(g, x, y, w, "lookDetails", "Labels Only When Looking", "Hide names until you look at the marker. Cleaner screen");
      y = this.toggleRow(g, x, y, w, "walls", "Show Through Walls", "Off: markers go faint when a block is in the way");
      y = this.toggleRow(g, x, y, w, "nearFade", "Fade Up Close", "Marker fades out when you're standing on it");
      this.row(g, "Size", "How big markers and labels are", x, y, w);
      this.stepper(g, x + w - 92, y + 9, WaypointStore.scale + "%", () -> WaypointStore.nudgeScale(-1), () -> WaypointStore.nudgeScale(1));
      y += 42;
      this.row(g, "Label Background", "How dark the box behind the name is", x, y, w);
      this.stepper(g, x + w - 92, y + 9, WaypointStore.bgOpacity + "%", () -> WaypointStore.nudgeBgOpacity(-1), () -> WaypointStore.nudgeBgOpacity(1));
      y += 42;
      this.row(g, "Max Distance", "Hide waypoints further away than this (blocks)", x, y, w);
      this.stepper(g, x + w - 92, y + 9, WaypointStore.maxDistanceLabel(), () -> WaypointStore.nudgeMaxDistance(-1), () -> WaypointStore.nudgeMaxDistance(1));
      y += 42;

      y = this.section(g, "FINDING THEM", x, y);
      y = this.toggleRow(g, x, y, w, "arrows", "Edge Arrows", "Arrows on the edge of your screen point to waypoints you can't see");
      y = this.toggleRow(g, x, y, w, "guide", "Guide", "Small panel: where the waypoint is from where you're standing");
      y = this.toggleRow(g, x, y, w, "guideBottom", "Guide Above Hotbar", "Off: the guide sits at the top, under the compass");

      y = this.section(g, "DEATHS", x, y);
      boolean deathOn = ModMenuPrefs.on("death_waypoints");
      this.row(g, "Death Waypoint", "Drop a marker where you die", x, y, w);
      int dsx = x + w - 50;
      this.click(dsx, y + 9, 38, 20, () -> {
         boolean next = !ModMenuPrefs.on("death_waypoints");
         ModMenuPrefs.setEnabled("death_waypoints", next);
         this.setToast(next ? "Death waypoints on." : "Death waypoints off.");
      });
      HudChrome.toggleSwitch(g, dsx, y + 9, deathOn);
      y += 42;
      this.row(g, "Keep Last Deaths", "Older death markers get removed", x, y, w);
      this.stepper(g, x + w - 92, y + 9, String.valueOf(WaypointStore.deathKeep()),
         () -> WaypointStore.setDeathKeep(WaypointStore.deathKeep() - 1), () -> WaypointStore.setDeathKeep(WaypointStore.deathKeep() + 1));
      y += 42;
      y = this.toggleRow(g, x, y, w, "clearDeath", "Clear When You Get Back", "Remove a death marker once you walk back to it");

      y = this.section(g, "", x, y);
      this.row(g, "Reset", "Put every display option back to default", x, y, w);
      this.pill(g, x + w - 12, y + 9, "Reset", () -> {
         WaypointStore.resetOptions();
         this.setToast("Waypoint display reset.");
      });
      this.unclip(g);
      this.drawScrollbar(g, x + w + 4, top, h, this.optScroll);
   }

   private int toggleRow(GuiGraphicsExtractor g, int x, int y, int w, String key, String label, String desc) {
      boolean on = WaypointStore.option(key);
      this.row(g, label, desc, x, y, w);
      int sx = x + w - 50;
      this.click(sx, y + 9, 38, 20, () -> {
         boolean next = WaypointStore.toggle(key);
         this.setToast(label + (next ? " on." : " off."));
      });
      HudChrome.toggleSwitch(g, sx, y + 9, on);
      return y + 42;
   }

   private int section(GuiGraphicsExtractor g, String label, int x, int y) {
      this.text(g, label, x + 2, y + 4, DIM);
      return y + 16;
   }

   private void row(GuiGraphicsExtractor g, String label, String desc, int x, int y, int w) {
      boolean hover = this.hot(x, y, w, 38);
      HudChrome.roundPanel(g, x, y, w, 38, 5, hover ? bg(TILE_HOVER) : bg(TILE), LINE);
      this.text(g, label, x + 12, y + 9, TEXT);
      this.text(g, this.fit(desc, w - 120), x + 12, y + 22, MUTE);
   }

   private void stepper(GuiGraphicsExtractor g, int x, int y, String value, Runnable minus, Runnable plus) {
      boolean mh = this.click(x, y, 20, 20, minus);
      boolean ph = this.click(x + 60, y, 20, 20, plus);
      HudChrome.roundFill(g, x, y, 20, 20, 3, mh ? HudChrome.accentFill(0.85F) : NEUTRAL);
      HudChrome.roundFill(g, x + 60, y, 20, 20, 3, ph ? HudChrome.accentFill(0.85F) : NEUTRAL);
      this.centered(g, "-", x + 10, y + 6, TEXT);
      this.centered(g, "+", x + 70, y + 6, TEXT);
      HudChrome.roundFill(g, x + 23, y, 34, 20, 3, bg(WELL));
      this.centered(g, value, x + 40, y + 6, TEXT);
   }

   private void pill(GuiGraphicsExtractor g, int right, int y, String label, Runnable action) {
      int w = Math.max(64, this.textW(label) + 20);
      int x = right - w;
      boolean hover = this.click(x, y, w, 20, action);
      HudChrome.roundFill(g, x, y, w, 20, 3, hover ? HudChrome.accentFill(0.85F) : NEUTRAL);
      this.centered(g, label, x + w / 2, y + 6, TEXT);
   }

   // ---------------------------------------------------------------- shared

   private static String dimName(String dim) {
      if (dim == null) {
         return "?";
      }

      return switch (dim) {
         case "minecraft:overworld" -> "Overworld";
         case "minecraft:the_nether" -> "Nether";
         case "minecraft:the_end" -> "End";
         default -> {
            int i = dim.indexOf(':');
            String s = i >= 0 ? dim.substring(i + 1) : dim;
            s = s.replace('_', ' ');
            yield s.isEmpty() ? dim : s.substring(0, 1).toUpperCase(Locale.ROOT) + s.substring(1);
         }
      };
   }

   private void setScrollArea(int x, int y, int w, int h, int contentH, boolean list) {
      this.scrollArea[0] = x;
      this.scrollArea[1] = y;
      this.scrollArea[2] = w;
      this.scrollArea[3] = h;
      this.scrollIsList = list;
      this.maxScroll = Math.max(0, contentH - h);
      if (list) {
         this.listScroll = Math.max(0, Math.min(this.maxScroll, this.listScroll));
      } else {
         this.optScroll = Math.max(0, Math.min(this.maxScroll, this.optScroll));
      }
   }

   private void drawScrollbar(GuiGraphicsExtractor g, int x, int y, int h, int scroll) {
      if (this.maxScroll <= 0) {
         return;
      }

      int thumb = Math.max(20, h * h / (h + this.maxScroll));
      int ty = y + (int)((long)(h - thumb) * scroll / this.maxScroll);
      HudChrome.roundFill(g, x, y, 3, h, 1, 0x10FFFFFF);
      HudChrome.roundFill(g, x, ty, 3, thumb, 1, HudChrome.accentFill(0.7F));
   }

   private void clip(GuiGraphicsExtractor g, int x, int y, int w, int h) {
      g.enableScissor(x, y, x + w, y + h);
      this.clipX0 = x;
      this.clipY0 = y;
      this.clipX1 = x + w;
      this.clipY1 = y + h;
   }

   private void unclip(GuiGraphicsExtractor g) {
      g.disableScissor();
      this.clipX0 = this.clipY0 = Integer.MIN_VALUE;
      this.clipX1 = this.clipY1 = Integer.MAX_VALUE;
   }

   private boolean hot(int x, int y, int w, int h) {
      return this.mx >= Math.max(x, this.clipX0)
         && this.my >= Math.max(y, this.clipY0)
         && this.mx < Math.min(x + w, this.clipX1)
         && this.my < Math.min(y + h, this.clipY1);
   }

   private boolean click(int x, int y, int w, int h, Runnable action) {
      int x0 = Math.max(x, this.clipX0);
      int y0 = Math.max(y, this.clipY0);
      int x1 = Math.min(x + w, this.clipX1);
      int y1 = Math.min(y + h, this.clipY1);
      if (x1 > x0 && y1 > y0) {
         this.clicks.add(new Click(x0, y0, x1, y1, action));
      }

      return this.hot(x, y, w, h);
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

   private String fitTail(String s, int max) {
      String out = s;
      while (out.length() > 1 && this.textW(out) > max) {
         out = out.substring(1);
      }

      return out;
   }

   // --------------------------------------------------------------- actions

   private void setPage(boolean display, boolean deaths) {
      this.commitEdit();
      if (this.deaths != deaths) {
         this.listScroll = 0;
         this.selectedId = null;
      }

      this.display = display;
      this.deaths = deaths;
      lastDisplay = display;
      lastDeaths = deaths;
   }

   private void select(String id) {
      if (!id.equals(this.selectedId)) {
         this.commitEdit();
      }

      this.selectedId = id;
   }

   private void commitEdit() {
      if (this.editing && this.selectedId != null) {
         WaypointStore.rename(this.selectedId, this.editBuf);
      }

      this.editing = false;
   }

   private void addHere() {
      Minecraft mc = this.minecraft;
      if (mc == null || mc.player == null) {
         return;
      }

      this.commitEdit();
      if (!ModMenuPrefs.on("waypoints")) {
         ModMenuPrefs.setEnabled("waypoints", true);
      }

      Waypoint w = WaypointController.quickAdd(mc);
      if (w != null) {
         this.selectedId = w.id;
         this.display = false;
         this.deaths = false;
         lastDisplay = false;
         lastDeaths = false;
         this.editing = true;
         this.editBuf = w.name;
         this.setToast("Added " + w.name + ". Type a name and press Enter.");
      }
   }

   private void goBack() {
      this.commitEdit();
      Minecraft mc = this.minecraft;
      if (mc != null) {
         mc.gui.setScreen(this.parent);
      }
   }

   public void onClose() {
      this.goBack();
   }

   private void setToast(String text) {
      this.toast = text == null ? "" : text;
      this.toastUntil = System.currentTimeMillis() + 2500L;
   }

   private String activeToast() {
      return !this.toast.isEmpty() && System.currentTimeMillis() <= this.toastUntil ? this.toast : "";
   }

   // ----------------------------------------------------------------- input

   public boolean mouseClicked(MouseButtonEvent event, boolean doubleClick) {
      if (event.button() != InputConstants.MOUSE_BUTTON_LEFT) {
         return super.mouseClicked(event, doubleClick);
      }

      double x = event.x() / this.ui;
      double y = event.y() / this.ui;
      // Clicking anywhere but the name field saves the name first.
      int[] f = this.fieldRect;
      boolean inField = f[2] > 0 && x >= f[0] && y >= f[1] && x < f[0] + f[2] && y < f[1] + f[3];
      if (this.editing && !inField) {
         this.commitEdit();
      }

      for (int i = this.clicks.size() - 1; i >= 0; i--) {
         Click c = this.clicks.get(i);
         if (x >= c.x0 && y >= c.y0 && x < c.x1 && y < c.y1) {
            c.action.run();
            return true;
         }
      }

      return true;
   }

   public boolean mouseScrolled(double mouseX, double mouseY, double scrollX, double scrollY) {
      int[] a = this.scrollArea;
      double x = mouseX / this.ui;
      double y = mouseY / this.ui;
      if (this.maxScroll > 0 && a[2] > 0 && x >= a[0] && x <= a[0] + a[2] + 8 && y >= a[1] && y <= a[1] + a[3]) {
         int step = (int)Math.round(scrollY * 24.0);
         if (this.scrollIsList) {
            this.listScroll = Math.max(0, Math.min(this.maxScroll, this.listScroll - step));
         } else {
            this.optScroll = Math.max(0, Math.min(this.maxScroll, this.optScroll - step));
         }

         return true;
      }

      return super.mouseScrolled(mouseX, mouseY, scrollX, scrollY);
   }

   public boolean keyPressed(KeyEvent event) {
      int key = event.key();
      if (this.rebinding) {
         if (key == InputConstants.KEY_ESCAPE) {
            this.rebinding = false;
            this.setToast("Key unchanged.");
         } else if (MenuKeyCodes.isKnownGlfw(key) && key != MenuKeyCodes.toGlfw(ModMenuPrefs.menuKeycode())) {
            WaypointStore.setAddKeycode(MenuKeyCodes.toUiohook(key));
            WaypointController.syncKeybind();
            this.rebinding = false;
            this.setToast("Quick add key set to " + MenuKeyCodes.label(WaypointStore.addKeycode()) + ".");
         } else {
            this.setToast("Can't use that key.");
         }

         return true;
      }

      if (this.editing) {
         if (key == InputConstants.KEY_ESCAPE) {
            this.editing = false;
         } else if (key == InputConstants.KEY_RETURN || key == InputConstants.KEY_NUMPADENTER) {
            this.commitEdit();
            this.setToast("Saved.");
         } else if (key == InputConstants.KEY_BACKSPACE) {
            if (!this.editBuf.isEmpty()) {
               this.editBuf = this.editBuf.substring(0, this.editBuf.length() - 1);
            }
         }

         return true;
      }

      if (key == InputConstants.KEY_ESCAPE) {
         this.goBack();
         return true;
      }

      return super.keyPressed(event);
   }

   public boolean charTyped(CharacterEvent event) {
      if (this.editing) {
         if (event.isAllowedChatCharacter() && this.editBuf.length() < 24) {
            this.editBuf = this.editBuf + event.codepointAsString();
         }

         return true;
      }

      return super.charTyped(event);
   }

   private record Click(int x0, int y0, int x1, int y1, Runnable action) {
   }
}
