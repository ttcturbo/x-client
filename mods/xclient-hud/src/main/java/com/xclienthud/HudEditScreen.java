package com.xclienthud;

import com.mojang.blaze3d.platform.InputConstants;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.network.chat.Component;

public final class HudEditScreen extends Screen {
   private static final int HANDLE = 8;
   private static final int HANDLE_HIT = 10;
   private static final int TOOL_H = 18;
   private static final int TOOL_PAD = 4;
   private static final int TOOL_BTN = 14;
   private static final int TOOL_GAP = 3;
   private HudPanel selected = HudPanel.ARMOR;
   private HudPanel dragging = null;
   private HudEditScreen.ResizeHandle resizing = null;
   private double dragOffX;
   private double dragOffY;
   private double resizeStartX;
   private double resizeStartY;
   private double resizeStartModScale;
   private int resizeStartPanelX;
   private int resizeStartPanelY;
   private int resizeStartW;
   private int resizeStartH;
   /** Selected Minecraft HUD piece (scoreboard, hotbar...); the X Client panels use {@link #selected}. */
   private VanillaHud.Piece piece = null;
   private boolean pieceDragging;
   private HudBounds pieceStart;
   private double pieceShiftX;
   private double pieceShiftY;
   private final int[][] pieceBtns = new int[3][];
   private final List<HudEditScreen.Entry> entries = new ArrayList<>();
   private int[] toolBarRect = null;
   private final int[][] toolBtnRects = new int[4][];

   public HudEditScreen() {
      super(Component.literal("HUD Layout"));
   }

   public boolean isPauseScreen() {
      return false;
   }

   public boolean isInGameUi() {
      return true;
   }

   protected void init() {
      this.refreshEntries();
      if (!ModMenuPrefs.adjusting()) {
         ModMenuPrefs.setAdjusting(true);
      }
   }

   public void tick() {
      this.refreshEntries();
   }

   public void extractRenderState(GuiGraphicsExtractor graphics, int mouseX, int mouseY, float partialTick) {
      // Light enough to see the HUD pieces being moved.
      graphics.fill(0, 0, this.width, this.height, 0x50000000);
      HudChrome.centerGuides(graphics, this.width, this.height);
      this.refreshEntries();
      String hint = this.hintText();
      int hw = this.font.width(hint) + 28;
      int hx = Math.max(8, (this.width - hw) / 2);
      int hy = 12;
      HudChrome.panel(graphics, hx, hy, hw, 22, -536344562, HudChrome.accentBorder(0.45F));
      graphics.text(this.font, hint, hx + 14, hy + 7, -1, false);

      this.drawPieces(graphics, mouseX, mouseY);

      for (HudEditScreen.Entry e : this.entries) {
         boolean sel = e.panel == this.selected;
         int color = sel ? HudChrome.accentBright(0.95F) : HudChrome.accentBright(0.55F);
         HudChrome.dashedOutline(graphics, e.bounds.x(), e.bounds.y(), e.bounds.w(), e.bounds.h(), color, sel);
         String label = e.panel.id;
         graphics.text(this.font, label, e.bounds.x() + 3, Math.max(2, e.bounds.y() - 10), color, false);
         if (sel) {
            this.drawHandles(graphics, e.bounds);
            this.layoutToolbar(e.bounds);
            this.drawToolbar(graphics);
         }
      }

      if (this.selected == null) {
         this.toolBarRect = null;
      }
   }

   /** No vanilla dimming: the HUD behind must stay readable while it is moved. */
   public void extractBackground(GuiGraphicsExtractor graphics, int mouseX, int mouseY, float partialTick) {
   }

   private void drawHandles(GuiGraphicsExtractor graphics, HudBounds b) {
      int fill = HudChrome.accentBright(0.95F);
      int edge = HudChrome.accentFill(0.75F);

      for (HudEditScreen.ResizeHandle h : HudEditScreen.ResizeHandle.values()) {
         int[] r = handleRect(b, h);
         boolean corner = h.corner;
         int color = corner ? fill : edge;
         graphics.fill(r[0], r[1], r[0] + r[2], r[1] + r[3], color);
      }
   }

   private void layoutToolbar(HudBounds b) {
      Font font = this.font;
      int sizeLabelW = font.width("Size");
      int opLabelW = font.width("Opacity");
      int groupGap = 10;
      int innerW = sizeLabelW + 3 + 14 + 3 + 14 + groupGap + opLabelW + 3 + 14 + 3 + 14;
      int barW = innerW + 8;
      int barH = 18;
      int x = b.x() + Math.max(0, (b.w() - barW) / 2);
      int y = b.y() - barH - 6;
      if (y < 2) {
         y = b.y() + b.h() + 6;
      }

      x = Math.max(2, Math.min(this.width - barW - 2, x));
      y = Math.max(2, Math.min(this.height - barH - 2, y));
      this.toolBarRect = new int[]{x, y, barW, barH};
      int cx = x + 4;
      int by = y + (barH - 14) / 2;
      cx += sizeLabelW + 3;
      this.toolBtnRects[0] = new int[]{cx, by, 14, 14};
      cx += 17;
      this.toolBtnRects[1] = new int[]{cx, by, 14, 14};
      cx += 14 + groupGap;
      cx += opLabelW + 3;
      this.toolBtnRects[2] = new int[]{cx, by, 14, 14};
      cx += 17;
      this.toolBtnRects[3] = new int[]{cx, by, 14, 14};
   }

   private void drawToolbar(GuiGraphicsExtractor graphics) {
      if (this.toolBarRect != null && this.selected != null) {
         int x = this.toolBarRect[0];
         int y = this.toolBarRect[1];
         int w = this.toolBarRect[2];
         int h = this.toolBarRect[3];
         HudChrome.panel(graphics, x, y, w, h, -267909106, HudChrome.accentBorder(0.55F));
         Font font = this.font;
         int sizeLabelW = font.width("Size");
         int opLabelW = font.width("Opacity");
         int groupGap = 10;
         int tx = x + 4;
         int ty = y + Math.max(1, (h - 9) / 2);
         graphics.text(font, "Size", tx, ty, HudChrome.accentBright(0.9F), false);
         tx += sizeLabelW + 3;
         this.drawToolBtn(graphics, this.toolBtnRects[0], "−");
         tx += 17;
         this.drawToolBtn(graphics, this.toolBtnRects[1], "+");
         tx += 14 + groupGap;
         graphics.text(font, "Opacity", tx, ty, HudChrome.accentBright(0.9F), false);
         this.drawToolBtn(graphics, this.toolBtnRects[2], "−");
         this.drawToolBtn(graphics, this.toolBtnRects[3], "+");
      }
   }

   private void drawToolBtn(GuiGraphicsExtractor graphics, int[] r, String label) {
      if (r != null) {
         int bg = HudChrome.withAlpha(0, 0.45F);
         int border = HudChrome.accentBright(0.7F);
         graphics.fill(r[0], r[1], r[0] + r[2], r[1] + r[3], bg);
         graphics.fill(r[0], r[1], r[0] + r[2], r[1] + 1, border);
         graphics.fill(r[0], r[1] + r[3] - 1, r[0] + r[2], r[1] + r[3], border);
         graphics.fill(r[0], r[1], r[0] + 1, r[1] + r[3], border);
         graphics.fill(r[0] + r[2] - 1, r[1], r[0] + r[2], r[1] + r[3], border);
         int tw = this.font.width(label);
         int tx = r[0] + Math.max(0, (r[2] - tw) / 2);
         int ty = r[1] + Math.max(0, (r[3] - 9) / 2);
         graphics.text(this.font, label, tx, ty, -1, false);
      }
   }

   private int hitToolbar(double mx, double my) {
      if (this.toolBarRect == null) {
         return -1;
      }

      for (int i = 0; i < this.toolBtnRects.length; i++) {
         int[] r = this.toolBtnRects[i];
         if (r != null && mx >= r[0] && my >= r[1] && mx < r[0] + r[2] && my < r[1] + r[3]) {
            return i;
         }
      }

      return mx >= this.toolBarRect[0]
            && my >= this.toolBarRect[1]
            && mx < this.toolBarRect[0] + this.toolBarRect[2]
            && my < this.toolBarRect[1] + this.toolBarRect[3]
         ? -2
         : -1;
   }

   private void drawPieces(GuiGraphicsExtractor g, int mx, int my) {
      VanillaHud.Piece hover = this.pieceDragging || this.hitTest(mx, my) != null ? null : this.hitPiece(mx, my);

      for (VanillaHud.Piece p : VanillaHud.Piece.values()) {
         if (!p.editable()) {
            continue;
         }
         HudBounds b = p.bounds(this.width, this.height);
         boolean sel = p == this.piece;
         int color = sel ? HudChrome.accentBright(0.95F) : HudChrome.accentBright(p == hover ? 0.8F : 0.35F);
         HudChrome.dashedOutline(g, b.x(), b.y(), b.w(), b.h(), color, sel);
         if (!sel && p != hover && !p.showing()) {
            g.text(this.font, p.label, b.x() + (b.w() - this.font.width(p.label)) / 2, b.y() + (b.h() - 8) / 2, color, false);
         }
         if (sel || p == hover) {
            g.text(this.font, p.label, Math.max(2, Math.min(this.width - this.font.width(p.label) - 2, b.x() + 3)), Math.max(2, b.y() - 10), color, true);
         }
         if (sel) {
            this.drawPieceBar(g, b);
         }
      }
   }

   private void drawPieceBar(GuiGraphicsExtractor g, HudBounds b) {
      int sizeW = this.font.width("Size");
      int resetW = this.font.width("Reset") + 8;
      int w = 4 + sizeW + 4 + 14 + 3 + 14 + 6 + resetW + 4;
      int x = Math.max(2, Math.min(this.width - w - 2, b.x() + (b.w() - w) / 2));
      int y = b.y() - 30;
      if (y < 2) {
         y = b.y() + b.h() + 6;
      }
      y = Math.max(2, Math.min(this.height - 20, y));
      HudChrome.panel(g, x, y, w, 18, -267909106, HudChrome.accentBorder(0.55F));
      g.text(this.font, "Size", x + 4, y + 5, HudChrome.accentBright(0.9F), false);
      int bx = x + 8 + sizeW;
      this.pieceBtns[0] = new int[]{bx, y + 2, 14, 14};
      this.pieceBtns[1] = new int[]{bx + 17, y + 2, 14, 14};
      this.pieceBtns[2] = new int[]{bx + 37, y + 2, resetW, 14};
      this.drawToolBtn(g, this.pieceBtns[0], "−");
      this.drawToolBtn(g, this.pieceBtns[1], "+");
      this.drawToolBtn(g, this.pieceBtns[2], "Reset");
   }

   /** The smallest Minecraft piece under the mouse, so hearts inside a big outline can still be picked. */
   private VanillaHud.Piece hitPiece(double mx, double my) {
      VanillaHud.Piece best = null;
      int bestArea = Integer.MAX_VALUE;

      for (VanillaHud.Piece p : VanillaHud.Piece.values()) {
         if (p.editable()) {
            HudBounds b = p.bounds(this.width, this.height);
            if (b.contains(mx, my) && b.w() * b.h() < bestArea) {
               best = p;
               bestArea = b.w() * b.h();
            }
         }
      }

      return best;
   }

   private boolean clickPieceBar(double mx, double my) {
      if (this.piece == null) {
         return false;
      }
      for (int i = 0; i < this.pieceBtns.length; i++) {
         int[] r = this.pieceBtns[i];
         if (r != null && mx >= r[0] && my >= r[1] && mx < r[0] + r[2] && my < r[1] + r[3]) {
            if (i == 2) {
               this.piece.reset();
               VanillaHud.save();
            } else {
               this.scalePiece(i == 0 ? -0.05 : 0.05);
            }
            return true;
         }
      }
      return false;
   }

   private void scalePiece(double delta) {
      this.piece.setScale(this.piece.scale() + delta);
      VanillaHud.save();
   }

   private String hintText() {
      if (this.piece != null) {
         return String.format(Locale.ROOT, "Drag · scroll or −/+ resize · right click resets · Esc  ·  %s  %d%%", this.piece.label, Math.round(this.piece.scale() * 100.0));
      }

      if (this.selected == null) {
         return "Drag · handles resize · Size/Opacity −/+ · Esc save";
      }

      int scalePct = Math.round(this.selected.scale() * 100.0F);
      int opPct = Math.round(this.selected.bgOpacity() * 100.0F);
      return String.format(Locale.ROOT, "Drag · handles · Size/Opacity −/+ · Esc  ·  %s  %d%% · bg %d%%", this.selected.id, scalePct, opPct);
   }

   public boolean mouseClicked(MouseButtonEvent event, boolean doubleClick) {
      if (event.button() == InputConstants.MOUSE_BUTTON_RIGHT && this.hitTest(event.x(), event.y()) == null) {
         VanillaHud.Piece p = this.hitPiece(event.x(), event.y());
         if (p != null) {
            p.reset();
            VanillaHud.save();
            return true;
         }
      }

      if (event.button() != InputConstants.MOUSE_BUTTON_LEFT) {
         return super.mouseClicked(event, doubleClick);
      }

      if (this.clickPieceBar(event.x(), event.y())) {
         return true;
      }

      if (this.selected != null) {
         int tool = this.hitToolbar(event.x(), event.y());
         if (tool >= 0) {
            switch (tool) {
               case 0:
                  this.nudgeScale(-0.05);
                  break;
               case 1:
                  this.nudgeScale(0.05);
                  break;
               case 2:
                  this.nudgeOpacity(-0.05);
                  break;
               case 3:
                  this.nudgeOpacity(0.05);
            }

            return true;
         }

         if (tool == -2) {
            return true;
         }

         HudEditScreen.Entry sel = this.find(this.selected);
         if (sel != null) {
            HudEditScreen.ResizeHandle handle = this.hitHandle(sel.bounds, event.x(), event.y());
            if (handle != null) {
               this.beginResize(sel, handle, event.x(), event.y());
               return true;
            }
         }
      }

      HudEditScreen.Entry hit = this.hitTest(event.x(), event.y());
      if (hit == null) {
         this.piece = this.hitPiece(event.x(), event.y());
         if (this.piece == null) {
            return false;
         }
         this.selected = null;
         this.toolBarRect = null;
         this.pieceDragging = true;
         this.pieceStart = this.piece.bounds(this.width, this.height);
         this.pieceShiftX = this.piece.shiftX(this.width);
         this.pieceShiftY = this.piece.shiftY(this.height);
         this.dragOffX = event.x();
         this.dragOffY = event.y();
         return true;
      } else {
         this.piece = null;
         this.selected = hit.panel;
         this.layoutToolbar(hit.bounds);
         HudEditScreen.ResizeHandle handle = this.hitHandle(hit.bounds, event.x(), event.y());
         if (handle != null) {
            this.beginResize(hit, handle, event.x(), event.y());
            return true;
         } else {
            this.dragging = hit.panel;
            this.resizing = null;
            this.dragOffX = event.x() - hit.bounds.x();
            this.dragOffY = event.y() - hit.bounds.y();
            return true;
         }
      }
   }

   private void beginResize(HudEditScreen.Entry entry, HudEditScreen.ResizeHandle handle, double mx, double my) {
      this.selected = entry.panel;
      this.dragging = null;
      this.resizing = handle;
      this.resizeStartX = mx;
      this.resizeStartY = my;
      this.resizeStartModScale = ModMenuPrefs.doublePref(entry.panel.id + "Scale", 1.0);
      this.resizeStartPanelX = entry.bounds.x();
      this.resizeStartPanelY = entry.bounds.y();
      this.resizeStartW = Math.max(8, entry.bounds.w());
      this.resizeStartH = Math.max(8, entry.bounds.h());
   }

   public boolean mouseDragged(MouseButtonEvent event, double dx, double dy) {
      if (event.button() != InputConstants.MOUSE_BUTTON_LEFT) {
         return super.mouseDragged(event, dx, dy);
      }

      if (this.pieceDragging && this.piece != null) {
         HudBounds b = this.pieceStart;
         double nx = Math.max(0, Math.min(Math.max(0, this.width - b.w()), b.x() + event.x() - this.dragOffX));
         double ny = Math.max(0, Math.min(Math.max(0, this.height - b.h()), b.y() + event.y() - this.dragOffY));
         this.piece.setShift(this.pieceShiftX + nx - b.x(), this.pieceShiftY + ny - b.y(), this.width, this.height);
         return true;
      }

      if (this.resizing != null && this.selected != null) {
         this.applyResize(event.x(), event.y());
         return true;
      }

      if (this.dragging == null) {
         return super.mouseDragged(event, dx, dy);
      }

      HudEditScreen.Entry hit = this.find(this.dragging);
      if (hit == null) {
         return true;
      }

      int nx = (int)Math.round(event.x() - this.dragOffX);
      int ny = (int)Math.round(event.y() - this.dragOffY);
      nx = Math.max(0, Math.min(this.width - hit.bounds.w(), nx));
      ny = Math.max(0, Math.min(this.height - hit.bounds.h(), ny));
      ModMenuPrefs.setPanelPos(this.dragging, nx, ny);
      return true;
   }

   private void applyResize(double mx, double my) {
      if (this.resizing != null && this.selected != null) {
         double dmx = mx - this.resizeStartX;
         double dmy = my - this.resizeStartY;

         double sx = switch (this.resizing) {
            case NW, SW, W -> -dmx;
            default -> 0.0;
            case NE, E, SE -> dmx;
         };

         double sy = switch (this.resizing) {
            case NW, N, NE -> -dmy;
            default -> 0.0;
            case SE, S, SW -> dmy;
         };
         double ratioW = (this.resizeStartW + sx) / this.resizeStartW;
         double ratioH = (this.resizeStartH + sy) / this.resizeStartH;

         double ratio = switch (this.resizing) {
            case N, S -> ratioH;
            default -> Math.abs(ratioW - 1.0) >= Math.abs(ratioH - 1.0) ? ratioW : ratioH;
            case E, W -> ratioW;
         };
         double next = Math.max(0.5, Math.min(2.0, this.resizeStartModScale * ratio));
         ModMenuPrefs.setPanelScale(this.selected.id, next);
         double scaleRatio = next / Math.max(0.01, this.resizeStartModScale);
         int newW = Math.max(8, (int)Math.round(this.resizeStartW * scaleRatio));
         int newH = Math.max(8, (int)Math.round(this.resizeStartH * scaleRatio));
         int nx = this.resizeStartPanelX;
         int ny = this.resizeStartPanelY;
         if (this.resizing.fixLeft) {
            nx = this.resizeStartPanelX + this.resizeStartW - newW;
         }

         if (this.resizing.fixTop) {
            ny = this.resizeStartPanelY + this.resizeStartH - newH;
         }

         nx = Math.max(0, Math.min(this.width - newW, nx));
         ny = Math.max(0, Math.min(this.height - newH, ny));
         ModMenuPrefs.setPanelPos(this.selected, nx, ny);
      }
   }

   public boolean mouseReleased(MouseButtonEvent event) {
      if (this.pieceDragging) {
         this.pieceDragging = false;
         VanillaHud.save();
      }

      this.dragging = null;
      this.resizing = null;
      return super.mouseReleased(event);
   }

   public boolean mouseScrolled(double mouseX, double mouseY, double scrollX, double scrollY) {
      if (this.piece != null && Math.abs(scrollY) >= 0.01) {
         this.scalePiece(scrollY > 0.0 ? 0.05 : -0.05);
         return true;
      }

      if (this.selected != null && !(Math.abs(scrollY) < 0.01)) {
         double cur = ModMenuPrefs.doublePref(this.selected.id + "Scale", 1.0);
         double next = Math.max(0.5, Math.min(2.0, cur + (scrollY > 0.0 ? 0.05 : -0.05)));
         ModMenuPrefs.setPanelScale(this.selected.id, next);
         return true;
      } else {
         return super.mouseScrolled(mouseX, mouseY, scrollX, scrollY);
      }
   }

   public boolean keyPressed(KeyEvent event) {
      if (event.key() == InputConstants.KEY_ESCAPE) {
         this.finish();
         return true;
      }

      if (this.piece != null) {
         if (event.key() == InputConstants.KEY_MINUS) {
            this.scalePiece(-0.05);
            return true;
         }

         if (event.key() == InputConstants.KEY_EQUALS || event.key() == InputConstants.KEY_ADD) {
            this.scalePiece(0.05);
            return true;
         }
      }

      if (this.selected != null) {
         if (event.key() == InputConstants.KEY_LBRACKET) {
            this.nudgeOpacity(-0.05);
            return true;
         }

         if (event.key() == InputConstants.KEY_RBRACKET) {
            this.nudgeOpacity(0.05);
            return true;
         }

         if (event.key() == InputConstants.KEY_MINUS) {
            this.nudgeScale(-0.05);
            return true;
         }

         if (event.key() == InputConstants.KEY_EQUALS || event.key() == InputConstants.KEY_ADD) {
            this.nudgeScale(0.05);
            return true;
         }
      }

      return super.keyPressed(event);
   }

   private void nudgeScale(double delta) {
      if (this.selected != null) {
         double cur = ModMenuPrefs.doublePref(this.selected.id + "Scale", 1.0);
         ModMenuPrefs.setPanelScale(this.selected.id, cur + delta);
      }
   }

   private void nudgeOpacity(double delta) {
      if (this.selected != null) {
         float cur = this.selected.bgOpacity();
         ModMenuPrefs.setPanelBgOpacity(this.selected.id, cur + delta);
      }
   }

   public void onClose() {
      this.finish();
   }

   private void finish() {
      HudEditController.markClosedLocally();
      ModMenuPrefs.setAdjusting(false);
      boolean backToMenu = HudEditController.shouldReturnToMenu();
      boolean backToPause = HudEditController.shouldReturnToPause();
      HudEditController.clearReturnToMenu();
      Minecraft mc = this.minecraft;
      if (mc != null) {
         ModMenuController.suppressBriefly();
         mc.gui.setScreen(backToMenu ? new ModMenuScreen() : (backToPause ? new XPauseScreen() : null));
      }
   }

   private void refreshEntries() {
      this.entries.clear();
      Minecraft mc = this.minecraft;
      if (mc != null && mc.player != null) {
         Font font = this.font;
         int gw = this.width;
         int gh = this.height;
         if (HudPanel.FPS.enabled()) {
            this.entries.add(new HudEditScreen.Entry(HudPanel.FPS, FpsRenderer.bounds(font, mc, gw, gh)));
         }

         if (HudPanel.ARMOR.enabled()) {
            this.entries.add(new HudEditScreen.Entry(HudPanel.ARMOR, ArmorRenderer.bounds(font, mc.player, gw, gh)));
         }

         if (HudPanel.KEYSTROKES.enabled()) {
            this.entries.add(new HudEditScreen.Entry(HudPanel.KEYSTROKES, KeystrokesRenderer.bounds(gw, gh)));
         }

         if (HudPanel.COMPASS.enabled()) {
            this.entries.add(new HudEditScreen.Entry(HudPanel.COMPASS, CompassRenderer.bounds(gw, gh)));
         }

         if (HudPanel.POTIONS.enabled()) {
            this.entries.add(new HudEditScreen.Entry(HudPanel.POTIONS, PotionsRenderer.bounds(font, mc.player, gw, gh)));
         }

         this.addTip(HudPanel.COORDS, "Coords", "0 0 0", false, font, gw, gh);
         this.addTip(HudPanel.PING, "Ping", PingTracker.format(mc), true, font, gw, gh);
         this.addTip(HudPanel.CLOCK, "Clock", "12:00:00 PM", true, font, gw, gh);
         this.addTip(HudPanel.SESSION, "Session", "0s", true, font, gw, gh);
         this.addTip(HudPanel.DIRECTION, "Direction", "north · 0°", false, font, gw, gh);
         this.addTip(HudPanel.MEMORY, "Memory", "1024 / 4096 MB", true, font, gw, gh);
         this.addTip(HudPanel.REACH, "Reach", "3.00 blocks", true, font, gw, gh);
         this.addTip(HudPanel.COMBO, "Combo", "No combo", true, font, gw, gh);
         this.addTip(HudPanel.SPEED, "Speed", "0.00 b/s", true, font, gw, gh);
         if (HudPanel.SERVER.enabled()) {
            this.entries.add(new HudEditScreen.Entry(HudPanel.SERVER,
               TipsRenderer.bounds(font, HudPanel.SERVER, "Server", InfoTracker.serverText(mc), false, gw, gh, TipsRenderer.serverLogo(mc))));
         }
         this.addTip(HudPanel.DAY, "Day", "Day 1", true, font, gw, gh);
         this.addTip(HudPanel.BIOME, "Biome", "Plains", false, font, gw, gh);
         this.addTip(HudPanel.CPS, "CPS", "0 | 0", true, font, gw, gh);
         this.addTip(HudPanel.POT_COUNTER, "Pots", "0", true, font, gw, gh);
         for (HudPanel p : new HudPanel[]{HudPanel.ITEMS, HudPanel.COOLDOWNS, HudPanel.TARGET, HudPanel.TOTEM_POPS, HudPanel.PEARL_TIMER, HudPanel.PACK, HudPanel.INVENTORY}) {
            if (p.enabled()) {
               HudBounds b = ExtraHud.previewBounds(p, font, mc, gw, gh);
               if (b != null) {
                  this.entries.add(new HudEditScreen.Entry(p, b));
               }
            }
         }
      }
   }

   private void addTip(HudPanel panel, String title, String sample, boolean large, Font font, int gw, int gh) {
      if (panel.enabled()) {
         this.entries.add(new HudEditScreen.Entry(panel, TipsRenderer.bounds(font, panel, title, sample, large, gw, gh)));
      }
   }

   private HudEditScreen.Entry hitTest(double mx, double my) {
      for (int i = this.entries.size() - 1; i >= 0; i--) {
         HudEditScreen.Entry e = this.entries.get(i);
         if (e.bounds.contains(mx, my) || this.hitHandle(e.bounds, mx, my) != null) {
            return e;
         }
      }

      return null;
   }

   private HudEditScreen.Entry find(HudPanel panel) {
      for (HudEditScreen.Entry e : this.entries) {
         if (e.panel == panel) {
            return e;
         }
      }

      return null;
   }

   private HudEditScreen.ResizeHandle hitHandle(HudBounds b, double mx, double my) {
      for (HudEditScreen.ResizeHandle h : HudEditScreen.ResizeHandle.values()) {
         int[] r = handleHitRect(b, h);
         if (mx >= r[0] && my >= r[1] && mx < r[0] + r[2] && my < r[1] + r[3]) {
            return h;
         }
      }

      return null;
   }

   private static int[] handleRect(HudBounds b, HudEditScreen.ResizeHandle h) {
      int cx = b.x() + b.w() / 2 - 4;
      int cy = b.y() + b.h() / 2 - 4;

      return switch (h) {
         case NW -> new int[]{b.x() - 4, b.y() - 4, 8, 8};
         case N -> new int[]{cx, b.y() - 4, 8, 8};
         case NE -> new int[]{b.x() + b.w() - 4, b.y() - 4, 8, 8};
         case E -> new int[]{b.x() + b.w() - 4, cy, 8, 8};
         case SE -> new int[]{b.x() + b.w() - 4, b.y() + b.h() - 4, 8, 8};
         case S -> new int[]{cx, b.y() + b.h() - 4, 8, 8};
         case SW -> new int[]{b.x() - 4, b.y() + b.h() - 4, 8, 8};
         case W -> new int[]{b.x() - 4, cy, 8, 8};
      };
   }

   private static int[] handleHitRect(HudBounds b, HudEditScreen.ResizeHandle h) {
      int[] r = handleRect(b, h);
      int pad = Math.max(0, 1);
      return new int[]{r[0] - pad, r[1] - pad, r[2] + pad * 2, r[3] + pad * 2};
   }

   private record Entry(HudPanel panel, HudBounds bounds) {
   }

   private enum ResizeHandle {
      NW(true, true, true),
      N(false, false, true),
      NE(true, false, true),
      E(false, false, false),
      SE(true, false, false),
      S(false, false, false),
      SW(true, true, false),
      W(false, true, false);

      final boolean corner;
      final boolean fixLeft;
      final boolean fixTop;

      ResizeHandle(boolean corner, boolean fixLeft, boolean fixTop) {
         this.corner = corner;
         this.fixLeft = fixLeft;
         this.fixTop = fixTop;
      }
   }
}
