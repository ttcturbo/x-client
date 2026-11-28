package com.xclienthud;

import com.mojang.blaze3d.platform.InputConstants;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.components.AbstractWidget;
import net.minecraft.client.gui.components.FriendsButton;
import net.minecraft.client.gui.components.events.GuiEventListener;
import net.minecraft.client.gui.screens.PauseScreen;
import net.minecraft.client.gui.screens.achievement.StatsScreen;
import net.minecraft.client.gui.screens.advancements.AdvancementsScreen;
import net.minecraft.client.gui.screens.social.SocialInteractionsScreen;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.network.chat.CommonComponents;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.FontDescription.Resource;
import net.minecraft.network.chat.Style;
import net.minecraft.network.chat.contents.TranslatableContents;
import net.minecraft.resources.Identifier;
import org.joml.Matrix3x2fStack;

/**
 * X Client's Esc menu, in the style of modern PvP clients: no boxed card, just the logo over the
 * blurred game and a column of glass buttons that slide in one after another, with pixel icons,
 * an accent bar that grows on hover and smooth color fades.
 *
 * It extends PauseScreen so the game, and any mod checking for the pause screen, treats it as
 * the real one; only the drawing and the buttons are ours.
 */
public final class XPauseScreen extends PauseScreen {
   private static final int COL_W = 196;
   private static final int GAP = 4;
   private static final int ROW_H = 20;
   private static final int PRIMARY_H = 24;
   private static final int LOGO = 20;
   private static final int HEAD_H = LOGO + 12;
   private static final int ROWS = 4;
   /** Logo, Back to Game, four rows, divider, leave button, status line. */
   private static final int TOTAL_H = HEAD_H + PRIMARY_H + 8 + (ROW_H + GAP) * ROWS - GAP + 13 + ROW_H + 12 + 9;
   /** Delay between buttons sliding in. */
   private static final float STAGGER_MS = 12.0F;
   private static final float ENTER_MS = 150.0F;

   private static final int BUTTON = 0x2A0C0C12;
   private static final int BUTTON_HOVER = 0x52181820;
   private static final int BUTTON_EDGE = 0x18FFFFFF;
   private static final int BUTTON_EDGE_HOVER = 0x40FFFFFF;
   private static final int LINE = 0x16FFFFFF;
   private static final int TEXT = 0xFFF4F4F7;
   private static final int SOFT = 0xFFC9C9D3;
   private static final int MUTE = 0xFF8A8A96;
   private static final int RED = 0xFFF06A72;
   private static final int RED_FILL = 0x40D4404A;
   private static final int RED_EDGE = 0x80D4404A;
   private static final Style FONT = Style.EMPTY.withFont(new Resource(Identifier.fromNamespaceAndPath("xclienthud", "hud")));

   /** Vanilla's own pause buttons; our column replaces them. Anything else came from a mod and stays. */
   private static final Set<String> VANILLA_KEYS = Set.of(
      "menu.returnToGame", "gui.advancements", "gui.stats", "menu.sendFeedback", "menu.reportBugs", "menu.options",
      "menu.multiplayerOptions.button", "menu.playerReporting", "menu.game", "menu.paused", "menu.disconnect", "menu.returnToMenu"
   );

   private final List<Click> clicks = new ArrayList<>();
   private final Map<String, Float> glow = new HashMap<>();
   private final long openedAt = System.currentTimeMillis();
   private long lastFrame = this.openedAt;
   private boolean arranged;
   private boolean leaving;
   private int order;
   private float ui = 1.0F;
   private int mx;
   private int my;

   public XPauseScreen() {
      super(true);
   }

   /**
    * Runs vanilla's init so mods that add to the pause menu (Essential and others) still get to,
    * then drops vanilla's own buttons. Mod buttons are arranged on the first frame, after
    * Fabric's after-init hooks have added theirs too.
    */
   protected void init() {
      super.init();
      this.arranged = false;
   }

   private void arrangeModButtons() {
      this.arranged = true;
      float ui = this.fitScale();
      int colX = Math.round(this.width / 2.0F - COL_W * ui / 2.0F);
      int colY = Math.round(this.height / 2.0F - TOTAL_H * ui / 2.0F);
      int colR = colX + Math.round(COL_W * ui);
      int colB = colY + Math.round(TOTAL_H * ui);
      List<AbstractWidget> covered = new ArrayList<>();
      for (GuiEventListener child : new ArrayList<GuiEventListener>(this.children())) {
         if (!(child instanceof AbstractWidget w)) {
            continue;
         }

         if (isVanilla(w)) {
            this.removeWidget(w);
         } else if (w.getX() < colR && w.getX() + w.getWidth() > colX && w.getY() < colB && w.getY() + w.getHeight() > colY) {
            covered.add(w);
         }
      }

      // Mod buttons that sat where vanilla's buttons were go in a column just under ours.
      int y = colB + 6;
      for (AbstractWidget w : covered) {
         w.setX(this.width / 2 - w.getWidth() / 2);
         w.setY(Math.min(y, this.height - w.getHeight() - 2));
         y += w.getHeight() + 4;
      }
   }

   private static boolean isVanilla(AbstractWidget w) {
      if (w instanceof FriendsButton) {
         return true;
      }

      return w.getMessage() != null && w.getMessage().getContents() instanceof TranslatableContents tc && VANILLA_KEYS.contains(tc.getKey());
   }

   private float fitScale() {
      return Math.min(1.0F, Math.min((this.width - 16) / (float)COL_W, (this.height - 12) / (float)TOTAL_H));
   }

   private static float easeOut(float t) {
      t = Math.max(0.0F, Math.min(1.0F, t));
      float u = 1.0F - t;
      return 1.0F - u * u * u * u; // quartic ease-out: quick start, soft landing
   }

   /** 0..1 entrance for the next element, each a little after the one before. */
   private float enter(long now) {
      float t = (now - this.openedAt - this.order++ * STAGGER_MS) / ENTER_MS;
      return easeOut(t);
   }

   public void extractRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick) {
      if (!this.arranged) {
         this.arrangeModButtons();
      }

      this.clicks.clear();
      this.order = 0;
      long now = System.currentTimeMillis();
      float dt = Math.min(0.1F, (now - this.lastFrame) / 1000.0F);
      this.lastFrame = now;
      float fade = easeOut((now - this.openedAt) / 120.0F);

      // Darken the blurred game, a little more at the edges so the column pops.
      g.fill(0, 0, this.width, this.height, HudChrome.withAlpha(0x05050A, 0.38F * fade));
      g.fillGradient(0, 0, this.width, this.height / 3, HudChrome.withAlpha(0, 0.35F * fade), 0);
      g.fillGradient(0, this.height * 2 / 3, this.width, this.height, 0, HudChrome.withAlpha(0, 0.45F * fade));

      this.ui = this.fitScale();
      this.mx = (int)Math.floor(mouseX / this.ui);
      this.my = (int)Math.floor(mouseY / this.ui);
      int x = Math.round((this.width / this.ui - COL_W) / 2.0F);
      int y = Math.round((this.height / this.ui - TOTAL_H) / 2.0F);

      Matrix3x2fStack pose = g.pose();
      pose.pushMatrix();
      pose.scale(this.ui, this.ui);

      // Logo and wordmark.
      float a = this.enter(now);
      String word = "X CLIENT";
      int wordW = Math.round(this.textW(word) * 1.5F);
      int headW = LOGO + 8 + wordW;
      int hx = x + (COL_W - headW) / 2;
      int hy = y;
      pose.pushMatrix();
      pose.translate(0.0F, (1.0F - a) * -5.0F);
      if (a > 0.4F) {
         MenuIcons.drawLogo(g, hx, hy, LOGO);
      }
      pose.translate(hx + LOGO + 7, hy + (LOGO - 12) / 2.0F + 1);
      pose.scale(1.5F, 1.5F);
      this.text(g, word, 0, 0, HudChrome.withAlpha(0xF4F4F7, a));
      pose.popMatrix();
      int row = y + HEAD_H;

      int half = (COL_W - GAP) / 2;
      int right = x + COL_W - half;

      this.primary(g, "Back to Game", x, row, COL_W, dt, now, this::resume);
      row += PRIMARY_H + 8;

      this.button(g, "gear", "Options", x, row, half, dt, now, () -> this.openOr(Compat.optionsScreen(this, this.minecraft.options)));
      this.button(g, "tab_all", "Mods", right, row, half, dt, now, () -> this.minecraft.gui.setScreen(new ModMenuScreen()));
      row += ROW_H + GAP;
      this.button(g, "tab_hud", "Edit HUD", x, row, half, dt, now, () -> HudEditController.openFromPause(this.minecraft));
      this.button(g, "edit", "Client Tools", right, row, half, dt, now, () -> this.minecraft.gui.setScreen(new XToolsScreen(this)));
      row += ROW_H + GAP;
      this.button(g, "advancements", "Advancements", x, row, half, dt, now,
         () -> this.minecraft.gui.setScreen(new AdvancementsScreen(this.minecraft.player.connection.getAdvancements(), this)));
      this.button(g, "stats", "Statistics", right, row, half, dt, now, () -> this.minecraft.gui.setScreen(new StatsScreen(this, this.minecraft.player.getStats())));
      row += ROW_H + GAP;
      if (this.minecraft.hasSingleplayerServer()) {
         this.button(g, "server", "Open to LAN / Multiplayer", x, row, COL_W, dt, now, () -> this.openOr(Compat.lanScreen(this)));
      } else {
         this.button(g, "player", "Players", x, row, COL_W, dt, now, () -> this.minecraft.gui.setScreen(new SocialInteractionsScreen(this)));
      }

      row += ROW_H + 6;
      float la = this.enter(now);
      g.fill(x + 24, row, x + COL_W - 24, row + 1, HudChrome.applyAlpha(LINE, la));
      row += 7;

      this.leave(g, x, row, COL_W, dt, now);
      row += ROW_H + 12;

      // Where you are and how it's going, quietly under everything.
      float sa = this.enter(now);
      String place = InfoTracker.serverText(this.minecraft);
      String detail = this.minecraft.isLocalServer() ? InfoTracker.dayText(this.minecraft) : PingTracker.format(this.minecraft);
      String status = this.fit(place, COL_W - this.textW(detail) - 24) + "  ·  " + detail;
      this.centered(g, status, x + COL_W / 2, row, HudChrome.applyAlpha(MUTE, sa));
      pose.popMatrix();

      // Buttons other mods added, drawn by vanilla on top of our backdrop.
      super.extractRenderState(g, mouseX, mouseY, partialTick);
   }

   private void primary(GuiGraphicsExtractor g, String label, int x, int y, int w, float dt, long now, Runnable action) {
      float a = this.enter(now);
      int yy = y;
      float hot = this.hover(label, x, y, w, PRIMARY_H, dt, action);
      Matrix3x2fStack pose = g.pose();
      pose.pushMatrix();
      // Slide in on sub-pixels and grow a touch on hover, both around the button's center.
      float cxp = x + w / 2.0F;
      float cyp = y + PRIMARY_H / 2.0F;
      pose.translate(cxp, cyp + (1.0F - a) * 6.0F);
      float grow = 1.0F + 0.02F * hot + 0.03F * (1.0F - a);
      pose.scale(grow, grow);
      pose.translate(-cxp, -cyp);
      int fill = HudChrome.lerpArgb(HudChrome.accentFill(0.88F), HudChrome.accentBright(1.0F), hot);
      HudChrome.smoothBox(g, x, yy, w, PRIMARY_H, 8.0F, 0.0F, HudChrome.applyAlpha(fill, a), 0);
      int color = luminance(ModMenuPrefs.accentArgb()) > 0.6F ? 0xFF101014 : TEXT;
      this.centered(g, label, x + w / 2, yy + (PRIMARY_H - 8) / 2, HudChrome.applyAlpha(color, a));
      pose.popMatrix();
   }

   /** Open a vanilla screen built through {@link Compat}; stays here if this version lacks it. */
   private void openOr(net.minecraft.client.gui.screens.Screen screen) {
      if (screen != null) {
         this.minecraft.gui.setScreen(screen);
      }
   }

   private void button(GuiGraphicsExtractor g, String icon, String label, int x, int y, int w, float dt, long now, Runnable action) {
      float a = this.enter(now);
      int yy = y;
      float hot = this.hover(label, x, y, w, ROW_H, dt, action);
      g.pose().pushMatrix();
      g.pose().translate(0.0F, (1.0F - a) * 6.0F);
      int fill = HudChrome.lerpArgb(BUTTON, BUTTON_HOVER, hot);
      int edge = HudChrome.lerpArgb(BUTTON_EDGE, HudChrome.accentBorder(0.55F), hot);
      HudChrome.smoothBox(g, x, yy, w, ROW_H, 7.0F, 0.5F, HudChrome.applyAlpha(fill, a), HudChrome.applyAlpha(edge, a));
      // Accent bar that grows from the middle of the left edge on hover.
      int barH = Math.round((ROW_H - 10) * hot);
      if (barH > 0) {
         HudChrome.smoothBox(g, x + 3, yy + (ROW_H - barH) / 2, 2, barH, 1.0F, 0.0F, HudChrome.applyAlpha(HudChrome.accentBright(1.0F), a), 0);
      }

      int contentW = 12 + 6 + this.textW(label);
      int cx = x + (w - contentW) / 2;
      g.pose().translate(hot * 2.0F, 0.0F);
      if (a > 0.6F) {
         MenuIcons.draw(g, icon, cx, yy + (ROW_H - 12) / 2, 12);
      }
      this.text(g, label, cx + 18, yy + (ROW_H - 8) / 2, HudChrome.applyAlpha(HudChrome.lerpArgb(SOFT, TEXT, hot), a));
      g.pose().popMatrix();
   }

   private void leave(GuiGraphicsExtractor g, int x, int y, int w, float dt, long now) {
      float a = this.enter(now);
      int yy = y;
      g.pose().pushMatrix();
      g.pose().translate(0.0F, (1.0F - a) * 6.0F);
      String label = this.leaving ? "Leaving..." : CommonComponents.disconnectButtonLabel(this.minecraft.isLocalServer()).getString();
      float hot = this.leaving ? 0.0F : this.hover("leave", x, y, w, ROW_H, dt, this::disconnect);
      HudChrome.smoothBox(g, x, yy, w, ROW_H, 7.0F, 0.5F, HudChrome.applyAlpha(HudChrome.lerpArgb(0x14D4404A, RED_FILL, hot), a),
         HudChrome.applyAlpha(HudChrome.lerpArgb(0x30D4404A, RED_EDGE, hot), a));
      int contentW = 12 + 6 + this.textW(label);
      int cx = x + (w - contentW) / 2;
      if (a > 0.6F) {
         MenuIcons.draw(g, "close", cx, yy + (ROW_H - 12) / 2, 12);
      }
      this.text(g, label, cx + 18, yy + (ROW_H - 8) / 2, HudChrome.applyAlpha(this.leaving ? MUTE : RED, a));
      g.pose().popMatrix();
   }

   /** Registers the button and returns its 0..1 hover fade, so colors ease instead of snapping. */
   private float hover(String id, int x, int y, int w, int h, float dt, Runnable action) {
      this.clicks.add(new Click(id, x, y, x + w, y + h, action));
      boolean over = this.mx >= x && this.my >= y && this.mx < x + w && this.my < y + h;
      float now = this.glow.getOrDefault(id, 0.0F);
      float next = over ? Math.min(1.0F, now + dt * 14.0F) : Math.max(0.0F, now - dt * 9.0F);
      this.glow.put(id, next);
      // Ease the fade itself so it starts and lands softly.
      return next * next * (3.0F - 2.0F * next);
   }

   private void resume() {
      this.minecraft.gui.setScreen(null);
   }

   /** Same path as vanilla's button, so an unsent player report still gets its warning. */
   private void disconnect() {
      this.leaving = true;
      this.minecraft.getReportingContext().draftReportHandled(this.minecraft, this, () -> this.minecraft.disconnectFromWorld(ClientLevel.DEFAULT_QUIT_MESSAGE), true);
   }

   public boolean mouseClicked(MouseButtonEvent event, boolean doubleClick) {
      if (event.button() == InputConstants.MOUSE_BUTTON_LEFT && !this.leaving) {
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
      if ((color >>> 24) < 8) {
         return; // fully faded: skip, fonts treat alpha 0 as opaque
      }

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

   private record Click(String id, int x0, int y0, int x1, int y1, Runnable action) {
   }
}
