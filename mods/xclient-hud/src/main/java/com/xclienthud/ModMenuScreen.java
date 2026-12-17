package com.xclienthud;

import com.mojang.blaze3d.platform.InputConstants;
import com.xclienthud.replay.Replay;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.CharacterEvent;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.FontDescription;
import net.minecraft.network.chat.Style;
import net.minecraft.network.chat.FontDescription.Resource;
import net.minecraft.resources.Identifier;
import org.joml.Matrix3x2fStack;

/**
 * Right-shift menu, laid out like Lunar Client's: top nav (Mods / Shaders / Settings), a
 * sidebar with search + categories, and a grid of mod tiles with an ENABLED / DISABLED bar.
 *
 * Every frame registers its clickable rects while drawing, so hit-testing always matches
 * what is on screen.
 */
public final class ModMenuScreen extends Screen {
   private static final int MENU_W = 800;
   private static final int MENU_H = 450;
   private static final int HEADER_H = 40;
   private static final int SIDE_W = 148;
   private static final int PAD = 10;
   private static final int GAP = 8;
   private static final int TILE_W = 100;
   private static final int TILE_H = 92;
   private static final int PACK_W = 160;
   private static final int PACK_H = 66;
   private static final int FOOTER_H = 18;

   private static final int BACKDROP = 0x000000;
   // Clean dark glass: one deep panel, soft hairlines, no blocky header strip.
   private static final int PANEL = 0xF2101014;
   private static final int SIDE = 0x9909090C;
   private static final int LINE = 0x12FFFFFF;
   private static final int TILE = 0xFF18181E;
   private static final int TILE_HOVER = 0xFF1F1F27;
   private static final int WELL = 0xFF0B0B0F;
   private static final int TEXT = 0xFFF2F2F5;
   private static final int MUTE = 0xFF9A9AA6;
   private static final int DIM = 0xFF62626E;
   private static final int ON = 0xFF1F9E57;
   private static final int ON_HOVER = 0xFF29B866;
   private static final int OFF = 0xFFAE323A;
   private static final int OFF_HOVER = 0xFFC93D46;
   private static final int NEUTRAL = 0xFF24242C;
   private static final int NEUTRAL_HOVER = 0xFF2F2F39;
   private static final int SOFT_HOVER = 0x12FFFFFF;

   /** Menu background colors fade with the Menu Opacity setting so the game shows through. */
   private static int bg(int color) {
      float a = ((color >>> 24) / 255.0F) * (float)ModMenuPrefs.menuOpacity();
      return HudChrome.withAlpha(color, a);
   }

   /** Smooth sans (Source Sans, same as the launcher) instead of the blocky Minecraft font. */
   private static final FontDescription MENU_FONT = new Resource(Identifier.fromNamespaceAndPath("xclienthud", "menu"));
   private static final FontDescription TITLE_FONT = new Resource(Identifier.fromNamespaceAndPath("xclienthud", "menu_title"));
   private static final Feature[] FEATURES = new Feature[]{
      new Feature("crosshair", "Crosshair", "Shapes, any color, opacity, outline and presets", Action.SETTINGS, Category.VISUALS),
      new Feature("fullbright", "Fullbright", "Brighter, more colorful world (adjustable)", Action.SETTINGS, Category.VISUALS),
      new Feature("motionBlur", "Motion Blur", "Smooth trail when you look or move (adjustable)", Action.SETTINGS, Category.VISUALS),
      new Feature("saturation", "Color Saturation", "Richer, brighter colors (adjustable)", Action.SETTINGS, Category.VISUALS),
      new Feature("slow_swing", "Swing Speed", "Slower arm / mining swing", Action.SETTINGS, Category.VISUALS),
      new Feature("viewmodel", "View Model", "Move, turn and scale your hands; swing and eating animations", Action.SETTINGS, Category.VISUALS),
      new Feature("no_fov_effects", "Static FOV", "Sprinting, speed and bows don't zoom your view", Action.NONE, Category.VISUALS),
      new Feature("no_hurt_cam", "No Hurt Cam", "Taking damage no longer shakes your camera", Action.NONE, Category.VISUALS),
      new Feature("clear_weather", "Clear Weather", "No rain, snow or storm sky (only for you)", Action.NONE, Category.VISUALS),
      new Feature("always_day", "Always Day", "Client sky stays noon (visual only)", Action.NONE, Category.VISUALS),
      new Feature("always_night", "Always Night", "Client sky stays midnight (visual only)", Action.NONE, Category.VISUALS),
      new Feature("hide_health", "Hide Health", "Hide the vanilla hearts bar", Action.NONE, Category.VISUALS),
      new Feature("hide_hunger", "Hide Hunger", "Hide the vanilla hunger bar", Action.NONE, Category.VISUALS),
      new Feature("zoom", "Zoom", "Hold C to zoom in smoothly (change the key in Controls)", Action.NONE, Category.VISUALS),
      new Feature("hit_color", "Hit Color", "Pick the color mobs and players flash when hit", Action.SETTINGS, Category.VISUALS),
      new Feature("clear_water", "Clear Water", "See much further underwater", Action.NONE, Category.VISUALS),
      new Feature("no_vignette", "No Vignette", "Removes the dark edges around the screen", Action.NONE, Category.VISUALS),
      new Feature("chunk_borders", "Chunk Borders", "Shows chunk edges around you (like F3 + G)", Action.NONE, Category.VISUALS),
      new Feature("freelook", "Free Look", "Hold Left Alt to look around without turning (key in Controls)", Action.NONE, Category.VISUALS),
      new Feature("no_fog", "No Fog", "Removes distance and weather fog (water and lava keep theirs)", Action.NONE, Category.VISUALS),
      new Feature("no_hand_dip", "No Hand Dip", "Your hand stays still when you switch items", Action.NONE, Category.VISUALS),
      new Feature("no_hand_sway", "No Hand Sway", "Your hands stay still when you look around", Action.NONE, Category.VISUALS),
      new Feature("self_nametag", "Self Nametag", "See your own name above your head in F5", Action.NONE, Category.VISUALS),
      new Feature("no_water_overlay", "No Water Overlay", "No dark wobbly texture over your view underwater", Action.NONE, Category.VISUALS),
      new Feature("particle_limiter", "Particle Limiter", "Shows one particle in three for clearer fights and more FPS", Action.NONE, Category.PERFORMANCE),
      new Feature("particle_editor", "Particle Editor", "Pick how many of each particle you see: off, less, normal or more", Action.SETTINGS, Category.VISUALS),
      new Feature("stretched_res", "Stretched Res", "Stretch the world wider: any ratio on a slider, or 4:3, 5:4, 16:10, 3:2", Action.SETTINGS, Category.VISUALS),
      new Feature("block_outline", "Block Outline", "Pick the color of the box around the block you look at", Action.SETTINGS, Category.VISUALS),
      new Feature("replay", "Replay", "Record your games and watch them back from any angle", Action.SETTINGS, Category.INTERFACE),
      new Feature("fps", "FPS Counter", "Frames per second overlay", Action.LAYOUT, Category.INTERFACE),
      new Feature("armor", "Armor Status", "Equipped armor and durability", Action.LAYOUT, Category.INTERFACE),
      new Feature("keystrokes", "Keystrokes", "WASD keys and CPS", Action.LAYOUT, Category.INTERFACE),
      new Feature("compass", "Compass", "Horizontal facing bar", Action.LAYOUT, Category.INTERFACE),
      new Feature("clock", "Clock", "Local time on the HUD", Action.LAYOUT, Category.INTERFACE),
      new Feature("session", "Session", "Elapsed play time", Action.LAYOUT, Category.INTERFACE),
      new Feature("coords", "Coordinates", "Live XYZ position", Action.LAYOUT, Category.INTERFACE),
      new Feature("ping", "Ping", "Server latency", Action.LAYOUT, Category.INTERFACE),
      new Feature("potions", "Potion Status", "Active status effects", Action.LAYOUT, Category.INTERFACE),
      new Feature("direction", "Direction", "Facing and yaw", Action.LAYOUT, Category.INTERFACE),
      new Feature("memory", "Memory", "Used Java memory on the HUD", Action.LAYOUT, Category.INTERFACE),
      new Feature("reach", "Reach Display", "How far away your last hit landed", Action.LAYOUT, Category.INTERFACE),
      new Feature("combo", "Combo Counter", "Hits in a row before you get hit back", Action.LAYOUT, Category.INTERFACE),
      new Feature("speed", "Speed", "Your movement speed in blocks per second", Action.LAYOUT, Category.INTERFACE),
      new Feature("server", "Server Info", "The server you are playing on", Action.LAYOUT, Category.INTERFACE),
      new Feature("day", "World Clock", "Which in-game day it is", Action.LAYOUT, Category.INTERFACE),
      new Feature("cps", "CPS", "Your left | right clicks per second", Action.LAYOUT, Category.INTERFACE),
      new Feature("pot_counter", "Pot Counter", "How many Instant Health splash potions you carry", Action.LAYOUT, Category.INTERFACE),
      new Feature("inventory", "Inventory HUD", "Your inventory shown on screen", Action.LAYOUT, Category.INTERFACE),
      new Feature("hide_boss_bars", "Hide Boss Bars", "No boss health bars at the top of the screen", Action.NONE, Category.INTERFACE),
      new Feature("hide_scoreboard", "Hide Scoreboard", "No server scoreboard on the right side", Action.NONE, Category.INTERFACE),
      new Feature("hide_titles", "Hide Titles", "No big title text in the middle of the screen", Action.NONE, Category.INTERFACE),
      new Feature("flight_speed", "Flight Speed", "Fly twice as fast in creative and spectator", Action.NONE, Category.INTERFACE),
      new Feature("auto_reconnect", "Auto Reconnect", "Rejoins the server 5 seconds after you get disconnected", Action.NONE, Category.INTERFACE),
      new Feature("chat_timestamps", "Chat Timestamps", "The time in front of every chat message", Action.NONE, Category.SOCIAL),
      new Feature("biome", "Biome", "The biome you're standing in", Action.LAYOUT, Category.INTERFACE),
      new Feature("tnt_countdown", "TNT Countdown", "Seconds left over every lit TNT", Action.NONE, Category.INTERFACE),
      new Feature("items", "Item Counter", "Totems, gapples, pearls, crystals and arrows you carry", Action.LAYOUT, Category.INTERFACE),
      new Feature("cooldowns", "Cooldowns", "Pearl, shield, wind charge and chorus cooldown timers", Action.LAYOUT, Category.INTERFACE),
      new Feature("target", "Target HUD", "Health, armor and distance of who you're fighting", Action.LAYOUT, Category.INTERFACE),
      new Feature("totem_pops", "Totem Pops", "How many totems each player has popped", Action.LAYOUT, Category.INTERFACE),
      new Feature("pearl_timer", "Pearl Timer", "Countdown until your ender pearl lands", Action.LAYOUT, Category.INTERFACE),
      new Feature("pack", "Pack Display", "The resource pack you're using", Action.LAYOUT, Category.INTERFACE),
      new Feature("food", "Food Preview", "Saturation and held food shown on your hunger bar", Action.LAYOUT, Category.INTERFACE),
      new Feature("media_player", "Now Playing", "Play YouTube or video links in a HUD over the game", Action.SETTINGS, Category.INTERFACE),
      new Feature("chat_keys", "Typing Sounds", "Creamy thock sounds when typing in chat", Action.NONE, Category.INTERFACE),
      new Feature("waypoints", "Waypoints", "Beams, labels and a guide to find your spots", Action.SETTINGS, Category.INTERFACE),
      new Feature("death_waypoints", "Death Waypoint", "Auto-mark where you die", Action.SETTINGS, Category.INTERFACE),
      new Feature("custom_pause", "Game Menu", "Clean X Client menu when you press Esc", Action.NONE, Category.INTERFACE),
      new Feature("inventory_logo", "Inventory Logo", "X Client watermark when your inventory is open", Action.NONE, Category.INTERFACE),
      new Feature("glass_mode", "Glass HUD", "Frosted glass HUDs, like the new iPhone icons", Action.NONE, Category.ENHANCED),
      new Feature("crystal", "End Crystals", "White cage, tint, bubble pop, deeper anchor sounds", Action.SETTINGS, Category.ENHANCED),
      new Feature("toggle_sprint", "Always Sprint", "Tap sprint once and it stays on while you move", Action.NONE, Category.PVP),
      new Feature("crystal_optimizer", "Crystal PvP", "Crystals vanish the instant you break them, no server wait", Action.NONE, Category.PVP),
      new Feature("anchor_optimizer", "Anchor Optimizer", "Charged anchors clear the instant you blow them up", Action.NONE, Category.PVP),
      new Feature("hitboxes", "Hitboxes", "Outlines every entity's hitbox (like F3 + B); color and look arrow in settings", Action.SETTINGS, Category.PVP),
      new Feature("low_fire", "Low Fire", "The on-fire flames sit lower so you can still see", Action.NONE, Category.PVP),
      new Feature("toggle_sneak", "Toggle Sneak", "Tap sneak once to keep sneaking, tap again to stop", Action.NONE, Category.PVP),
      new Feature("snaplook", "Snap Look", "Hold Y to look at yourself from the front (key in Controls)", Action.NONE, Category.PVP),
      new Feature("low_health_warning", "Low Health Warning", "Red pulsing screen edges at 3 hearts or less", Action.NONE, Category.PVP)
   };
   /** Shown with a NEW badge on their tile. */
   private static final java.util.Set<String> NEW_IDS = java.util.Set.of(
      "zoom", "hit_color", "clear_water", "no_vignette", "chunk_borders", "hitboxes", "low_fire", "toggle_sneak",
      "freelook", "no_fog", "no_hand_dip", "block_outline", "biome", "tnt_countdown", "low_health_warning",
      "no_water_overlay", "particle_limiter", "cps", "pot_counter", "inventory", "hide_boss_bars", "hide_scoreboard", "hide_titles",
      "flight_speed", "chat_timestamps", "snaplook", "auto_reconnect", "no_hand_sway", "self_nametag", "particle_editor", "replay"
   );
   private static final Category[] CATEGORIES = Category.values();
   private static final View[] VIEWS = View.values();

   /** Remembered between opens, like Lunar. */
   private static View lastView = View.MODS;
   private static Category lastCategory = Category.ALL;

   private View view = lastView;
   private Category category = lastCategory;
   private String query = "";
   private boolean searchFocused;
   private boolean rebinding;
   private String toast = "";
   private long toastUntil;
   private String hoverDesc;
   private long openedAt = System.currentTimeMillis();
   /** Pack waiting to load ("" = shaders off); applied once the loading notice has been drawn. */
   private String pendingShader;
   private int pendingFrames;

   private int menuX;
   private int menuY;
   private int menuW;
   private int menuH;
   private int scroll;
   /** What is drawn: eases toward scroll every frame, so the wheel glides instead of jumping 24 px. */
   private float scrollShown;
   private long lastFrameNanos;
   /** When the tab / category last changed: the new content slides in. */
   private long contentChangedAt;
   private int maxScroll;
   private final int[] scrollArea = new int[4];

   private int mx;
   private int my;
   private int clipX0 = Integer.MIN_VALUE;
   private int clipY0 = Integer.MIN_VALUE;
   private int clipX1 = Integer.MAX_VALUE;
   private int clipY1 = Integer.MAX_VALUE;
   private final List<Click> clicks = new ArrayList<>();
   /** Scrollbar track: x, y, height, thumb height (height 0 = no scrollbar). */
   private final int[] bar = new int[4];
   private boolean draggingBar;
   private double barGrab;
   private boolean movingMenu;
   private double moveLastX;
   private double moveLastY;
   /** Where the player dragged the menu, from centered. */
   private static int offsetX;
   private static int offsetY;

   public ModMenuScreen() {
      super(Component.literal("X Client"));
   }

   public boolean isRebinding() {
      return this.rebinding;
   }

   public boolean isPauseScreen() {
      return false;
   }

   public void removed() {
      Compat.textInput(this.minecraft, this, false);
      super.removed();
   }

   protected void init() {
      // Typing anywhere searches: 26.3 only sends typed characters while text input is on.
      Compat.textInput(this.minecraft, this, true);
      this.openedAt = System.currentTimeMillis();
      ShaderPacks.rescan();
      this.layout();
   }

   public void tick() {
      ModMenuPrefs.tick();
      // Iris compiles the pack on this thread and the game freezes until it is done, so only
      // start once the "Loading shaders" notice is on screen.
      if (this.pendingShader != null && this.pendingFrames >= 2) {
         String name = this.pendingShader.isEmpty() ? null : this.pendingShader;
         this.pendingShader = null;
         this.setToast(ShaderPacks.apply(name));
      }
   }

   private void queueShader(String name) {
      if (this.pendingShader == null) {
         this.pendingShader = name == null ? "" : name;
         this.pendingFrames = 0;
      }
   }

   private void drawShaderLoading(GuiGraphicsExtractor g) {
      this.pendingFrames++;
      g.fill(this.menuX + 1, this.menuY + HEADER_H + 1, this.menuX + this.menuW - 1, this.menuY + this.menuH - 1, 0xE60B0B0E);
      int cx = this.menuX + this.menuW / 2;
      int cy = this.menuY + this.menuH / 2;
      boolean off = this.pendingShader.isEmpty();
      MenuIcons.draw(g, "shaders", cx - 16, cy - 48, 32);
      this.centered(g, off ? "Turning shaders off..." : "Loading " + this.fit(ShaderPacks.prettyName(this.pendingShader), 300) + "...", cx, cy - 6, TEXT);
      if (!off && ShaderPacks.irisLoaded()) {
         this.centered(g, "The game will freeze while the shaders compile.", cx, cy + 10, 0xFFE8C77A);
         this.centered(g, "This can take up to a minute the first time. Don't close Minecraft.", cx, cy + 22, 0xFFE8C77A);
      }
   }

   private float ui = 1.0F;

   private void layout() {
      // Everything below runs in menu units: screen units / ui. Below 100% it is a plain zoom;
      // above, the frame is capped so the menu never grows past the screen.
      // Never zoom past the point where the header tabs and sidebar would collide.
      float fit = Math.max(1.0F, Math.min((this.width - 24) / 420.0F, (this.height - 24) / 240.0F));
      this.ui = Math.min((float)ModMenuPrefs.menuScale(), fit);
      this.menuW = Math.min(Math.min(MENU_W, this.width - 24), Math.round((this.width - 24) / this.ui));
      this.menuH = Math.min(Math.min(MENU_H, this.height - 24), Math.round((this.height - 24) / this.ui));
      // Centered, plus wherever the player dragged it (kept on screen, remembered between opens).
      int cx = Math.round((this.width / this.ui - this.menuW) / 2.0F);
      int cy = Math.round((this.height / this.ui - this.menuH) / 2.0F);
      int maxX = Math.max(0, cx - 4);
      int maxY = Math.max(0, cy - 4);
      offsetX = Math.max(-maxX, Math.min(maxX, offsetX));
      offsetY = Math.max(-maxY, Math.min(maxY, offsetY));
      this.menuX = cx + offsetX;
      this.menuY = cy + offsetY;
   }

   // ---------------------------------------------------------------- render

   public void extractRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick) {
      this.extractTransparentBackground(g);
      this.layout();
      this.clicks.clear();
      this.hoverDesc = null;
      this.mx = (int)Math.floor(mouseX / this.ui);
      this.my = (int)Math.floor(mouseY / this.ui);
      clearRect(this.scrollArea);
      this.maxScroll = 0;

      this.advanceScroll();
      float t = Math.min(1.0F, (System.currentTimeMillis() - this.openedAt) / 160.0F);
      float ease = 1.0F - (1.0F - t) * (1.0F - t) * (1.0F - t);
      g.fill(0, 0, this.width, this.height, HudChrome.withAlpha(BACKDROP, 0.5F * ease));
      Matrix3x2fStack pose = g.pose();
      pose.pushMatrix();
      float s = 0.96F + 0.04F * ease;
      float cx = this.width / 2.0F;
      float cy = this.height / 2.0F;
      pose.translate(cx, cy);
      pose.scale(s, s);
      pose.translate(-cx, -cy);
      pose.scale(this.ui, this.ui);

      HudChrome.smoothBox(g, this.menuX - 2, this.menuY + 4, this.menuW + 4, this.menuH + 4, 14.0F, 0.0F, 0x66000000, 0);
      HudChrome.smoothBox(g, this.menuX, this.menuY, this.menuW, this.menuH, 12.0F, 0.5F, bg(PANEL), 0x1FFFFFFF);
      if (this.view != View.SETTINGS) {
         int top = this.menuY + HEADER_H + 1;
         HudChrome.smoothBox(g, this.menuX + 6, top + 4, SIDE_W - 6, this.menuY + this.menuH - top - 10, 9.0F, 0.0F, bg(SIDE), 0);
      }

      this.drawHeader(g);
      float slide = this.contentSlide();
      if (slide > 0.0F) {
         pose.pushMatrix();
         pose.translate(0.0F, slide);
      }
      switch (this.view) {
         case MODS -> this.drawMods(g);
         case SHADERS -> this.drawShaders(g);
         case SETTINGS -> this.drawSettings(g);
      }
      if (slide > 0.0F) {
         pose.popMatrix();
      }

      this.drawFooter(g);
      if (this.pendingShader != null) {
         this.clicks.clear();
         this.drawShaderLoading(g);
      }
      pose.popMatrix();
   }

   private void drawHeader(GuiGraphicsExtractor g) {
      int x = this.menuX + 1;
      int y = this.menuY + 1;
      int w = this.menuW - 2;
      g.fill(x + 12, y + HEADER_H, x + w - 12, y + HEADER_H + 1, LINE);
      MenuIcons.drawLogo(g, x + 14, y + 10, 20);
      // Tabs: a rounded segmented control in the middle of the header.
      int labelsW = 0;
      for (View v : VIEWS) {
         labelsW += this.textW(v.label);
      }
      // On a small window the tab icons go first, then the name next to the logo.
      int room = w - 34 - (replayOn() ? this.replayWidth() + 12 : 0);
      boolean icons = 92 + labelsW + 40 * VIEWS.length <= room;
      int tabPad = icons ? 40 : 18;
      boolean name = 92 + labelsW + tabPad * VIEWS.length <= room;
      if (name) {
         this.title(g, "X Client", x + 40, y + 15, TEXT);
      }
      int navW = 0;
      int[] widths = new int[VIEWS.length];
      for (int i = 0; i < VIEWS.length; i++) {
         widths[i] = this.textW(VIEWS[i].label) + tabPad;
         navW += widths[i];
      }

      int segH = 26;
      int nx = this.menuX + (this.menuW - navW) / 2;
      if (replayOn()) {
         // Keep room for the replay buttons between the tabs and the close button.
         nx = Math.max(this.menuX + (name ? 92 : 44), Math.min(nx, x + w - 34 - this.replayWidth() - 12 - navW));
         this.drawReplayButtons(g, x + w - 34 - 6, y + (HEADER_H - 22) / 2);
      }
      int ny = y + (HEADER_H - segH) / 2;
      HudChrome.smoothBox(g, nx - 3, ny - 3, navW + 6, segH + 6, 9.0F, 0.5F, 0x66000000, LINE);
      for (int i = 0; i < VIEWS.length; i++) {
         View v = VIEWS[i];
         boolean on = v == this.view;
         boolean hover = this.click(nx, ny, widths[i], segH, () -> this.setView(v));
         if (on) {
            HudChrome.smoothBox(g, nx, ny, widths[i], segH, 7.0F, 0.0F, HudChrome.accentFill(0.92F), 0);
         } else if (hover) {
            HudChrome.smoothBox(g, nx, ny, widths[i], segH, 7.0F, 0.0F, SOFT_HOVER, 0);
         }

         if (!icons) {
            // No room: label only.
         } else if (on) {
            // Same color as the label so the icon stays visible on a light (e.g. white) accent.
            MenuIcons.draw(g, v.icon, nx + 11, ny + 7, 12, this.onAccent());
         } else {
            MenuIcons.draw(g, v.icon, nx + 11, ny + 7, 12);
         }
         this.text(g, v.label, nx + (icons ? 29 : 9), ny + 9, on ? this.onAccent() : (hover ? 0xFFD6D6DE : MUTE));
         nx += widths[i];
      }

      int cs = 22;
      int cxp = x + w - cs - 12;
      int cyp = y + (HEADER_H - cs) / 2;
      boolean hover = this.click(cxp, cyp, cs, cs, this::onClose);
      HudChrome.smoothBox(g, cxp, cyp, cs, cs, 7.0F, 0.0F, hover ? 0xCCD4404A : 0x14FFFFFF, 0);
      MenuIcons.draw(g, "close", cxp + 4, cyp + 4, 14);
   }

   /** The replay buttons only show while the Replay module is on. */
   private static boolean replayOn() {
      return Replay.available() && ModMenuPrefs.on("replay");
   }

   private int replayWidth() {
      int save = Replay.buffering() ? this.textW(this.saveLabel()) + 20 : 0;
      return save + (Replay.recording() ? 22 * 3 + 8 + this.textW(Replay.recordingTime()) + 22 + 4 : (this.replaySmall() ? 26 : 34 + this.textW("Record")) + 22);
   }

   /** Not much room in the header: the Record button is only its dot. */
   private boolean replaySmall() {
      return this.menuW < 560;
   }

   private String saveLabel() {
      return (this.replaySmall() ? "Save " : "Save last ") + Replay.bufferLength();
   }

   /** Record / pause / stop and the replay list, right of the tabs. Laid out from the right edge. */
   private void drawReplayButtons(GuiGraphicsExtractor g, int right, int y) {
      int x = right - 22;
      if (this.iconButton(g, x, y, 22, "replay_list", TEXT, () -> this.minecraft.gui.setScreen(Replay.listScreen(this)))) {
         this.hoverDesc = "Watch your replays";
      }
      if (Replay.buffering()) {
         int w = this.textW(this.saveLabel()) + 16;
         x -= w + 4;
         boolean hover = this.click(x, y, w, 22, () -> this.setToast(Replay.saveBuffer()));
         HudChrome.smoothBox(g, x, y, w, 22, 7.0F, 0.0F, HudChrome.accentFill(hover ? 1.0F : 0.85F), 0);
         this.text(g, this.saveLabel(), x + 8, y + 7, this.onAccent());
         if (hover) {
            this.hoverDesc = "Replay buffer: saves what just happened as a replay";
         }
      }
      if (Replay.recording()) {
         x -= 26;
         if (this.iconButton(g, x, y, 22, "replay_stop", TEXT, () -> this.setToast(Replay.stop()))) {
            this.hoverDesc = "Stop and save the replay";
         }
         x -= 26;
         boolean paused = Replay.recordingPaused();
         if (this.iconButton(g, x, y, 22, paused ? "replay_play" : "replay_pause", TEXT, () -> this.setToast(Replay.togglePause()))) {
            this.hoverDesc = paused ? "Keep recording" : "Pause recording";
         }
         String time = Replay.recordingTime();
         int tw = this.textW(time);
         x -= tw + 8;
         this.text(g, time, x, y + 8, paused ? MUTE : TEXT);
         MenuIcons.draw(g, "replay_record", x - 16, y + 5, 12, paused || System.currentTimeMillis() / 600L % 2L == 0L ? 0xFF7A3038 : 0xFFFF4A55);
      } else if (!Replay.watching()) {
         boolean small = this.replaySmall();
         int w = small ? 22 : 28 + this.textW("Record");
         x -= w + 4;
         boolean hover = this.click(x, y, w, 22, () -> this.setToast(Replay.record()));
         HudChrome.smoothBox(g, x, y, w, 22, 7.0F, 0.0F, hover ? 0x40FF4A55 : 0x14FFFFFF, 0);
         MenuIcons.draw(g, "replay_record", x + (small ? 5 : 7), y + 5, 12, 0xFFFF4A55);
         if (!small) {
            this.text(g, "Record", x + 22, y + 7, TEXT);
         }
         if (hover) {
            this.hoverDesc = "Record a replay you can watch from any angle";
         }
      }
   }

   private boolean iconButton(GuiGraphicsExtractor g, int x, int y, int size, String icon, int color, Runnable action) {
      boolean hover = this.click(x, y, size, size, action);
      HudChrome.smoothBox(g, x, y, size, size, 7.0F, 0.0F, hover ? NEUTRAL_HOVER : 0x14FFFFFF, 0);
      MenuIcons.draw(g, icon, x + 5, y + 5, 12, color);
      return hover;
   }

   private void drawFooter(GuiGraphicsExtractor g) {
      int x = this.view == View.SETTINGS ? this.menuX + PAD + 2 : this.menuX + SIDE_W + PAD + 2;
      int y = this.menuY + this.menuH - FOOTER_H + 4;
      String toastText = this.activeToast();
      if (!toastText.isEmpty()) {
         this.text(g, this.fit(toastText, this.menuX + this.menuW - PAD - x), x, y, HudChrome.accentBright(1.0F));
      } else if (this.hoverDesc != null) {
         this.text(g, this.fit(this.hoverDesc, this.menuX + this.menuW - PAD - x), x, y, MUTE);
      } else {
         this.text(g, ModMenuPrefs.on("menu_key") ? MenuKeyCodes.label(ModMenuPrefs.menuKeycode()) + " opens this menu  -  Esc closes" : "Open this menu from Mods in the Esc menu  -  Esc closes", x, y, DIM);
      }
   }

   // ------------------------------------------------------------------ mods

   private void drawMods(GuiGraphicsExtractor g) {
      int sx = this.menuX + 1;
      int sy = this.menuY + HEADER_H + 2;
      int sh = this.menuY + this.menuH - 1 - sy;

      // search
      int bx = sx + 13;
      int by = sy + 13;
      int shown = 0;
      for (Category c : CATEGORIES) {
         if (c == Category.ALL || c == Category.FAVORITES || !this.itemsFor(c, "").isEmpty()) {
            shown++;
         }
      }
      // Too short for the full list: Edit HUD Layout shrinks to an icon beside the search box.
      boolean tight = (sh - 18 - 26 - 6 - 58) / Math.max(1, shown) < 14;
      int bw = SIDE_W - 20 - (tight ? 26 : 0);
      boolean searchHover = this.click(bx, by, bw, 22, () -> this.searchFocused = true);
      HudChrome.smoothBox(g, bx, by, bw, 22, 7.0F, 0.5F, bg(WELL), this.searchFocused ? HudChrome.accentFill(0.7F) : (searchHover ? 0x30FFFFFF : LINE));
      MenuIcons.draw(g, "search", bx + 6, by + 5, 12);
      boolean caret = this.searchFocused && System.currentTimeMillis() / 500L % 2L == 0L;
      if (this.query.isEmpty()) {
         this.text(g, caret ? "|" : "Search modules", bx + 22, by + 7, caret ? TEXT : DIM);
      } else {
         String q = this.fitTail(this.query, bw - 32);
         this.text(g, q + (caret ? "|" : ""), bx + 22, by + 7, TEXT);
         boolean clearHover = this.click(bx + bw - 16, by + 4, 13, 14, () -> {
            this.query = "";
            this.scroll = 0;
         });
         this.text(g, "x", bx + bw - 12, by + 7, clearHover ? TEXT : MUTE);
      }

      // categories
      if (!tight) {
         this.text(g, "Categories", sx + 15, sy + 46, DIM);
      }
      int cy = sy + (tight ? 42 : 58);
      // Rows shrink so every category fits above the Edit HUD Layout button.
      int step = Math.max(12, Math.min(26, (sy + sh - (tight ? 6 : 18 + 26 + 6) - cy) / Math.max(1, shown)));
      int rowH = step - 2;
      int rowTextY = (rowH - 8) / 2;
      for (Category c : CATEGORIES) {
         if (c != Category.ALL && c != Category.FAVORITES && this.itemsFor(c, "").isEmpty()) {
            continue;
         }
         boolean on = c == this.category;
         boolean hover = this.click(sx + 11, cy, SIDE_W - 16, rowH, () -> this.setCategory(c));
         if (on) {
            HudChrome.smoothBox(g, sx + 11, cy, SIDE_W - 16, rowH, 7.0F, 0.0F, HudChrome.accentFill(0.18F), 0);
         } else if (hover) {
            HudChrome.smoothBox(g, sx + 11, cy, SIDE_W - 16, rowH, 7.0F, 0.0F, SOFT_HOVER, 0);
         }

         MenuIcons.draw(g, c.icon, sx + 18, cy + (rowH - 12) / 2, 12);
         this.text(g, c.label, sx + 36, cy + rowTextY, on ? TEXT : (hover ? 0xFFD6D6DE : MUTE));
         String count = String.valueOf(this.itemsFor(c, "").size());
         this.text(g, count, sx + SIDE_W - 13 - this.textW(count), cy + rowTextY, on ? HudChrome.accentBright(1.0F) : DIM);
         cy += step;
      }

      // edit hud
      int ex = sx + 13;
      int ey = sy + sh - 18 - 26;
      int ew = SIDE_W - 20;
      String label = "Edit HUD Layout";
      if (tight) {
         if (this.iconButton(g, bx + bw + 4, by, 22, "edit", TEXT, this::openHudEditor)) {
            this.hoverDesc = label;
         }
      } else {
         boolean editHover = this.click(ex, ey, ew, 26, this::openHudEditor);
         HudChrome.smoothBox(g, ex, ey, ew, 26, 8.0F, 0.0F, HudChrome.accentFill(editHover ? 1.0F : 0.85F), 0);
         int lw = 12 + 6 + this.textW(label);
         MenuIcons.draw(g, "edit", ex + (ew - lw) / 2, ey + 7, 12);
         this.text(g, label, ex + (ew - lw) / 2 + 18, ey + 9, this.onAccent());
      }

      // content
      int x = this.menuX + SIDE_W + 2 + PAD;
      int y = sy + PAD - 2;
      int w = this.menuX + this.menuW - PAD - 4 - x;
      int bottom = this.menuY + this.menuH - FOOTER_H;
      List<Object> items = this.itemsFor(this.category, this.query);

      String title = this.query.isEmpty() ? this.category.title : "Results for \"" + this.fit(this.query, 120) + "\"";
      this.title(g, title, x, y + 1, TEXT);
      String right;
      if (this.category == Category.FONTS) {
         right = GameFont.titleOf(GameFont.currentId());
      } else {
         int enabled = 0;
         for (Object o : items) {
            if (o instanceof Feature f && ModMenuPrefs.on(f.id)) {
               enabled++;
            }
         }

         right = enabled + " / " + items.size() + " enabled";
      }

      this.text(g, right, x + w - this.textW(right), y + 2, MUTE);
      int gy = y + 18;
      int gh = bottom - gy;
      if (items.isEmpty()) {
         String none = this.query.isEmpty() ? "Click the star on any module to add it here" : "No modules match \"" + this.fit(this.query, 160) + "\"";
         this.centered(g, none, x + w / 2, gy + gh / 2 - 4, MUTE);
         return;
      }

      int cols = Math.max(1, (w + GAP) / (TILE_W + GAP));
      int tw = (w - GAP * (cols - 1)) / cols;
      int rows = (items.size() + cols - 1) / cols;
      this.setScrollArea(x, gy, w, gh, rows * (TILE_H + GAP) - GAP);
      this.clip(g, x, gy, w, gh);

      for (int i = 0; i < items.size(); i++) {
         int tx = x + i % cols * (tw + GAP);
         int ty = gy + i / cols * (TILE_H + GAP) - this.scrollY();
         if (ty + TILE_H < gy || ty > gy + gh) {
            continue;
         }

         if (items.get(i) instanceof Feature f) {
            this.drawFeatureTile(g, f, tx, ty, tw, TILE_H);
         } else if (items.get(i) instanceof GameFont.Option opt) {
            this.drawFontTile(g, opt, tx, ty, tw, TILE_H);
         }
      }

      this.unclip(g);
      this.drawScrollbar(g, x + w + 3, gy, gh);
   }

   private void drawFeatureTile(GuiGraphicsExtractor g, Feature f, int x, int y, int w, int h) {
      boolean on = ModMenuPrefs.on(f.id);
      boolean hover = this.click(x, y, w, h, () -> this.toggle(f));
      if (hover) {
         this.hoverDesc = f.desc;
      }

      // Card: on = faint accent glow, off = plain. A switch instead of a red/green bar.
      int cardFill = on ? HudChrome.accentFill(hover ? 0.16F : 0.11F) : (hover ? bg(TILE_HOVER) : bg(TILE));
      int edge = on ? HudChrome.accentFill(hover ? 0.75F : 0.45F) : (hover ? 0x33FFFFFF : LINE);
      HudChrome.smoothBox(g, x, y, w, h, 9.0F, 0.75F, cardFill, edge);
      MenuIcons.draw(g, "replay".equals(f.id) ? "replay_record" : f.id, x + (w - 30) / 2, y + 12, 30);
      this.centered(g, this.fit(f.title, w - 12), x + w / 2, y + 50, on ? TEXT : 0xFFC4C4CE);

      // Star: gold when it's a favorite, faint until you point at the tile.
      boolean favorite = ModMenuPrefs.isFavorite(f.id);
      int starX = x + w - 20;
      boolean starHover = this.click(starX, y + 4, 16, 16, () -> {
         ModMenuPrefs.toggleFavorite(f.id);
         this.setToast(f.title + (favorite ? " removed from favorites." : " added to favorites."));
      });
      MenuIcons.draw(g, favorite ? "star_on" : "star", starX + 2, y + 6, 12, favorite ? 0xFFFFC83D : starHover ? 0xFFFFE08A : hover ? 0xFF8A8A96 : 0xFF45454F);
      if (starHover) {
         this.hoverDesc = favorite ? "Remove " + f.title + " from favorites" : "Add " + f.title + " to favorites";
      }

      int by = y + h - 25;
      if (f.action != Action.NONE) {
         int gx = x + 8;
         boolean gearHover = this.click(gx, by, 18, 18, () -> this.beginAction(f));
         HudChrome.smoothBox(g, gx, by, 18, 18, 6.0F, 0.0F, gearHover ? NEUTRAL_HOVER : 0x14FFFFFF, 0);
         MenuIcons.draw(g, "gear", gx + 3, by + 3, 12);
         if (gearHover) {
            this.hoverDesc = f.action == Action.LAYOUT ? f.title + " settings: size, background, what it shows" : f.title + " options";
         }
      }

      this.miniSwitch(g, x + w - 8 - 30, by + 1, on);
   }

   private void drawFontTile(GuiGraphicsExtractor g, GameFont.Option opt, int x, int y, int w, int h) {
      boolean selected = GameFont.currentId().equals(opt.id());
      boolean hover = this.click(x, y, w, h, () -> this.setToast(GameFont.apply(opt.id())));
      if (hover) {
         this.hoverDesc = opt.bundled() ? "Bundled pixel font" : "Game font";
      }

      HudChrome.smoothBox(g, x, y, w, h, 9.0F, 0.75F, selected ? HudChrome.accentFill(0.11F) : (hover ? bg(TILE_HOVER) : bg(TILE)), selected ? HudChrome.accentFill(0.6F) : (hover ? 0x33FFFFFF : LINE));
      GameFont.drawPreviewA(g, this.font, opt, x + (w - 28) / 2, y + 10, 28, TEXT);
      this.centered(g, this.fit(opt.title(), w - 10), x + w / 2, y + 49, TEXT);
      int bx = x + 6;
      int by = y + h - 26;
      int bw = w - 12;
      HudChrome.smoothBox(g, bx, by, bw, 20, 7.0F, 0.0F, selected ? HudChrome.accentFill(0.9F) : (hover ? NEUTRAL_HOVER : NEUTRAL), 0);
      this.centered(g, selected ? "Selected" : "Select", bx + bw / 2, by + 7, selected ? this.onAccent() : TEXT);
   }

   private List<Object> itemsFor(Category c, String q) {
      List<Object> items = new ArrayList<>();
      String needle = q.toLowerCase(Locale.ROOT).trim();
      if (c == Category.FONTS) {
         for (GameFont.Option opt : GameFont.list()) {
            if (opt.available() && (needle.isEmpty() || opt.title().toLowerCase(Locale.ROOT).contains(needle))) {
               items.add(opt);
            }
         }

         return items;
      }

      for (Feature f : FEATURES) {
         if ("replay".equals(f.id) && !Replay.available()) {
            continue;
         }
         if ((c == Category.ALL || f.category == c || c == Category.FAVORITES && ModMenuPrefs.isFavorite(f.id))
            && (needle.isEmpty() || f.title.toLowerCase(Locale.ROOT).contains(needle) || f.desc.toLowerCase(Locale.ROOT).contains(needle))) {
            items.add(f);
         }
      }

      if (c == Category.ALL) {
         // Favorites come first; everything else keeps its order.
         items.sort(java.util.Comparator.comparing(o -> !ModMenuPrefs.isFavorite(((Feature)o).id)));
      }

      return items;
   }

   // --------------------------------------------------------------- shaders

   private void drawShaders(GuiGraphicsExtractor g) {
      int sx = this.menuX + 1;
      int sy = this.menuY + HEADER_H + 2;
      int sh = this.menuY + this.menuH - 1 - sy;
      boolean iris = ShaderPacks.irisLoaded();
      String active = ShaderPacks.active();
      List<ShaderPacks.Pack> packs = ShaderPacks.list();

      int bx = sx + 13;
      int bw = SIDE_W - 20;
      boolean toggleHover = this.click(bx, sy + 14, bw, 30, this::toggleShaders);
      HudChrome.smoothBox(g, bx, sy + 14, bw, 30, 8.0F, 0.5F, toggleHover ? bg(TILE_HOVER) : bg(TILE), LINE);
      this.text(g, "Shaders", bx + 10, sy + 25, TEXT);
      this.miniSwitch(g, bx + bw - 10 - 30, sy + 21, active != null);

      this.text(g, "Active pack", sx + 15, sy + 58, DIM);
      this.text(g, active != null ? this.fit(ShaderPacks.prettyName(active), bw - 4) : "None", sx + 12, sy + 70, active != null ? TEXT : MUTE);

      int by = sy + 88;
      if (this.sideButton(g, bx, by, bw, "gear", "Shader Options", iris && active != null)) {
         if (iris) {
            this.hoverDesc = active != null ? "Quality, shadows and more for this pack (Iris)" : "Turn a pack on to change its options";
         }
      }

      by += 26;
      if (this.sideButton(g, bx, by, bw, null, "Open Folder", true)) {
         this.hoverDesc = "Opens your shaderpacks folder";
      }

      by += 26;
      if (this.sideButton(g, bx, by, bw, null, "Refresh", true)) {
         this.hoverDesc = "Look for new packs in the folder";
      }

      if (!iris) {
         int ny = sy + sh - 62;
         HudChrome.roundFill(g, bx, ny, bw, 54, 4, 0x22D4A13A);
         g.textWithWordWrap(this.font, this.styled("Iris isn't running. Pick a pack, then restart and X Client adds it."), bx + 6, ny + 6, bw - 12, 0xFFE8C77A, false);
      }

      int x = this.menuX + SIDE_W + 2 + PAD;
      int y = sy + PAD - 2;
      int w = this.menuX + this.menuW - PAD - 4 - x;
      int bottom = this.menuY + this.menuH - FOOTER_H;
      this.title(g, "Shader Packs", x, y + 1, TEXT);
      String count = packs.size() == 1 ? "1 pack" : packs.size() + " packs";
      this.text(g, count, x + w - this.textW(count), y + 2, MUTE);
      int gy = y + 18;
      int gh = bottom - gy;
      if (packs.isEmpty()) {
         MenuIcons.draw(g, "shaders", x + w / 2 - 16, gy + gh / 2 - 44, 32);
         this.centered(g, "No shader packs yet", x + w / 2, gy + gh / 2 - 4, TEXT);
         this.centered(g, "Add packs from the X Client launcher's Shaders page,", x + w / 2, gy + gh / 2 + 10, MUTE);
         this.centered(g, "or drop .zip files into the shaderpacks folder.", x + w / 2, gy + gh / 2 + 22, MUTE);
         return;
      }

      int cols = Math.max(1, (w + GAP) / (PACK_W + GAP));
      int tw = (w - GAP * (cols - 1)) / cols;
      int rows = (packs.size() + cols - 1) / cols;
      this.setScrollArea(x, gy, w, gh, rows * (PACK_H + GAP) - GAP);
      this.clip(g, x, gy, w, gh);

      for (int i = 0; i < packs.size(); i++) {
         int tx = x + i % cols * (tw + GAP);
         int ty = gy + i / cols * (PACK_H + GAP) - this.scrollY();
         if (ty + PACK_H >= gy && ty <= gy + gh) {
            this.drawPackTile(g, packs.get(i), tx, ty, tw, PACK_H, packs.get(i).name().equals(active));
         }
      }

      this.unclip(g);
      this.drawScrollbar(g, x + w + 3, gy, gh);
   }

   private void drawPackTile(GuiGraphicsExtractor g, ShaderPacks.Pack pack, int x, int y, int w, int h, boolean active) {
      boolean hover = this.click(x, y, w, h, () -> {
         if (active) {
            this.setToast(ShaderPacks.prettyName(pack.name()) + " is already on.");
         } else {
            this.queueShader(pack.name());
         }
      });
      if (hover) {
         this.hoverDesc = pack.name();
      }

      HudChrome.smoothBox(g, x, y, w, h, 9.0F, 0.75F, active ? HudChrome.accentFill(0.11F) : (hover ? bg(TILE_HOVER) : bg(TILE)), active ? HudChrome.accentFill(0.6F) : (hover ? 0x33FFFFFF : LINE));
      HudChrome.smoothBox(g, x + 6, y + 6, 26, 26, 7.0F, 0.0F, bg(WELL), 0);
      MenuIcons.draw(g, "shaders", x + 8, y + 8, 22);
      this.text(g, this.fit(ShaderPacks.prettyName(pack.name()), w - 46), x + 38, y + 9, TEXT);
      this.text(g, pack.folder() ? "Folder" : formatSize(pack.size()), x + 38, y + 21, MUTE);
      int bx = x + 6;
      int by = y + h - 26;
      int bw = w - 12;
      HudChrome.smoothBox(g, bx, by, bw, 20, 7.0F, 0.0F, active ? HudChrome.accentFill(0.9F) : (hover ? NEUTRAL_HOVER : NEUTRAL), 0);
      this.centered(g, active ? "Active" : "Load", bx + bw / 2, by + 7, active ? this.onAccent() : TEXT);
   }

   /** Returns hover. Click actions for the sidebar buttons are keyed by label. */
   private boolean sideButton(GuiGraphicsExtractor g, int x, int y, int w, String icon, String label, boolean enabled) {
      boolean hover = this.click(x, y, w, 22, () -> this.sideAction(label));
      HudChrome.smoothBox(g, x, y, w, 22, 7.0F, 0.0F, hover && enabled ? NEUTRAL_HOVER : NEUTRAL, 0);
      int lw = this.textW(label) + (icon != null ? 18 : 0);
      int lx = x + (w - lw) / 2;
      if (icon != null) {
         MenuIcons.draw(g, icon, lx, y + 4, 14);
         lx += 18;
      }

      this.text(g, label, lx, y + 7, enabled ? TEXT : DIM);
      return hover;
   }

   private void sideAction(String label) {
      switch (label) {
         case "Shader Options" -> {
            if (!ShaderPacks.irisLoaded()) {
               this.setToast("Shader options need Iris. Restart Minecraft after picking a pack.");
            } else if (ShaderPacks.active() == null) {
               this.setToast("Turn a shader pack on first.");
            } else if (!ShaderPacks.openIrisScreen(this.minecraft, this)) {
               this.setToast("Couldn't open Iris's shader screen.");
            }
         }
         case "Open Folder" -> ShaderPacks.openFolder();
         case "Refresh" -> {
            ShaderPacks.rescan();
            int n = ShaderPacks.list().size();
            this.setToast("Found " + n + (n == 1 ? " pack." : " packs."));
         }
      }
   }

   private void toggleShaders() {
      if (ShaderPacks.active() != null) {
         this.queueShader(null);
         return;
      }

      List<ShaderPacks.Pack> packs = ShaderPacks.list();
      if (packs.isEmpty()) {
         this.setToast("Add a shader pack first.");
         return;
      }

      String saved = ShaderPacks.savedPack();
      String pick = packs.get(0).name();
      for (ShaderPacks.Pack p : packs) {
         if (p.name().equals(saved)) {
            pick = saved;
         }
      }

      this.queueShader(pick);
   }

   private static String formatSize(long bytes) {
      if (bytes >= 1048576L) {
         return String.format(Locale.ROOT, "%.1f MB", bytes / 1048576.0);
      }

      return Math.max(1L, bytes / 1024L) + " KB";
   }

   // -------------------------------------------------------------- settings

   private void drawSettings(GuiGraphicsExtractor g) {
      int top = this.menuY + HEADER_H + 2 + PAD;
      int bottom = this.menuY + this.menuH - FOOTER_H;
      int w = Math.min(540, this.menuW - PAD * 2 - 12);
      int x = this.menuX + (this.menuW - w) / 2;
      int h = bottom - top;
      int contentH = 4 * 16 + 16 * 42;
      this.setScrollArea(x, top, w, h, contentH);
      this.clip(g, x, top, w, h);
      int y = top - this.scrollY();

      y = this.section(g, "General", x, y);
      this.row(g, "UI Scale", "Changes the size of this menu. The HUD stays the same", x, y, w);
      this.stepper(g, x + w - 92, y + 9, (int)Math.round(ModMenuPrefs.menuScale() * 100.0) + "%", true,
         () -> ModMenuPrefs.nudgeMenuScale(-1), () -> ModMenuPrefs.nudgeMenuScale(1));
      y += 42;
      this.row(g, "HUD Scale", "Makes the whole HUD bigger or smaller", x, y, w);
      this.stepper(g, x + w - 92, y + 9, (int)Math.round(ModMenuPrefs.hudScale() * 100.0) + "%", true,
         () -> ModMenuPrefs.nudgeHudScale(-1), () -> ModMenuPrefs.nudgeHudScale(1));
      y += 42;
      this.row(g, "Menu Opacity", "See-through background for this menu", x, y, w);
      this.stepper(g, x + w - 92, y + 9, (int)Math.round(ModMenuPrefs.menuOpacity() * 100.0) + "%", true,
         () -> ModMenuPrefs.nudgeMenuOpacity(-1), () -> ModMenuPrefs.nudgeMenuOpacity(1));
      y += 42;
      this.row(g, "Icon Opacity", "How bright the mod icons are", x, y, w);
      this.stepper(g, x + w - 92, y + 9, (int)Math.round(ModMenuPrefs.iconOpacity() * 100.0) + "%", true,
         () -> ModMenuPrefs.nudgeIconOpacity(-1), () -> ModMenuPrefs.nudgeIconOpacity(1));
      y += 42;
      boolean keyOn = ModMenuPrefs.on("menu_key");
      this.row(g, "Menu Key", keyOn ? "Key that opens this menu while you play" : "Off: open this menu from Mods in the Esc menu", x, y, w);
      int keySwitch = x + w - 50;
      this.click(keySwitch, y + 9, 38, 20, () -> {
         boolean next = !ModMenuPrefs.on("menu_key");
         ModMenuPrefs.setFlag("menu_key", next);
         this.rebinding = false;
         this.setToast(next ? "Menu key on." : "Menu key off. Use Mods in the Esc menu.");
      });
      HudChrome.toggleSwitch(g, keySwitch, y + 9, keyOn);
      String chip = this.rebinding ? "Press a key..." : MenuKeyCodes.label(ModMenuPrefs.menuKeycode());
      this.pill(g, x + w - 60, y + 9, chip, this.rebinding, !keyOn ? () -> this.setToast("Turn the menu key on to change it.") : () -> {
         this.rebinding = !this.rebinding;
         this.setToast(this.rebinding ? "Press a key... Escape cancels." : "Keybind unchanged.");
      });
      y += 42;
      boolean outline = ModMenuPrefs.on("text_outline");
      this.row(g, "Text Outline", "Dark outline around HUD text so it reads on any background", x, y, w);
      int outlineSwitch = x + w - 50;
      this.click(outlineSwitch, y + 9, 38, 20, () -> {
         boolean next = !ModMenuPrefs.on("text_outline");
         ModMenuPrefs.setFlag("text_outline", next);
         this.setToast(next ? "Text outline on." : "Text outline off.");
      });
      HudChrome.toggleSwitch(g, outlineSwitch, y + 9, outline);
      y += 42;
      this.row(g, "HUD Layout", "Move and resize every HUD, scoreboard and hotbar too", x, y, w);
      this.pill(g, x + w - 12, y + 9, "Edit HUD", false, this::openHudEditor);
      y += 42;

      y = this.section(g, "Capture", x, y);
      RecordingBridge.tick();
      boolean rec = RecordingBridge.isRecording();
      this.row(g, "Recording", rec ? "Recording now" : "Clip your gameplay with the X Client recorder", x, y, w);
      this.pill(g, x + w - 12, y + 9, rec ? "Stop" : "Record", rec, () -> {
         RecordingBridge.toggle();
         this.setToast(RecordingBridge.isRecording() ? "Recording..." : "Recording stopped.");
      });
      y += 42;

      y = this.section(g, "Waypoints", x, y);
      y = this.waypointToggle(g, x, y, w, "beam", "Waypoint Beams", "Light beam going up from each waypoint");
      y = this.waypointToggle(g, x, y, w, "guide", "Waypoint Guide", "Shows where your waypoint is from where you're standing");
      y = this.waypointToggle(g, x, y, w, "arrows", "Edge Arrows", "Arrows on the screen edge point to waypoints you can't see");
      this.row(g, "Waypoint Size", "How big markers and labels are", x, y, w);
      this.stepper(g, x + w - 92, y + 9, WaypointStore.scale + "%", true, () -> WaypointStore.nudgeScale(-1), () -> WaypointStore.nudgeScale(1));
      y += 42;
      this.row(g, "Death Waypoints Kept", "How many death markers to remember", x, y, w);
      this.stepper(g, x + w - 92, y + 9, String.valueOf(WaypointStore.deathKeep()), true,
         () -> WaypointStore.setDeathKeep(WaypointStore.deathKeep() - 1), () -> WaypointStore.setDeathKeep(WaypointStore.deathKeep() + 1));
      y += 42;
      this.row(g, "All Waypoint Options", "Your waypoints, colors, icons, coords, distance and more", x, y, w);
      this.pill(g, x + w - 12, y + 9, "Open", false, () -> {
         if (this.minecraft != null) {
            this.minecraft.gui.setScreen(new WaypointSettingsScreen(this));
         }
      });
      y += 42;

      y = this.section(g, "Motion Blur", x, y);
      boolean blurOn = ModMenuPrefs.motionBlur();
      this.row(g, "Motion Blur", "Trail when you look or move", x, y, w);
      int swx = x + w - 50;
      this.click(swx, y + 9, 38, 20, () -> {
         boolean next = !ModMenuPrefs.motionBlur();
         ModMenuPrefs.setMotionBlur(next);
         this.setToast(next ? "Motion blur on." : "Motion blur off.");
      });
      HudChrome.toggleSwitch(g, swx, y + 9, blurOn);
      y += 42;
      this.row(g, "Strength", blurOn ? "How long the trail lingers" : "Turn motion blur on to adjust", x, y, w);
      this.stepper(g, x + w - 92, y + 9, String.valueOf(ModMenuPrefs.motionBlurStrength()), blurOn,
         () -> ModMenuPrefs.setMotionBlurStrength(ModMenuPrefs.motionBlurStrength() - 1),
         () -> ModMenuPrefs.setMotionBlurStrength(ModMenuPrefs.motionBlurStrength() + 1));
      this.unclip(g);
      this.drawScrollbar(g, x + w + 4, top, h);
   }

   private int waypointToggle(GuiGraphicsExtractor g, int x, int y, int w, String key, String label, String desc) {
      this.row(g, label, desc, x, y, w);
      int sx = x + w - 50;
      this.click(sx, y + 9, 38, 20, () -> {
         boolean next = WaypointStore.toggle(key);
         this.setToast(label + (next ? " on." : " off."));
      });
      HudChrome.toggleSwitch(g, sx, y + 9, WaypointStore.option(key));
      return y + 42;
   }

   private int section(GuiGraphicsExtractor g, String label, int x, int y) {
      this.text(g, label, x + 4, y + 5, DIM);
      return y + 18;
   }

   private void row(GuiGraphicsExtractor g, String label, String desc, int x, int y, int w) {
      boolean hover = this.hot(x, y, w, 38);
      HudChrome.smoothBox(g, x, y, w, 38, 9.0F, 0.5F, hover ? bg(TILE_HOVER) : bg(TILE), LINE);
      this.text(g, label, x + 14, y + 9, TEXT);
      this.text(g, desc, x + 14, y + 22, MUTE);
   }

   private void stepper(GuiGraphicsExtractor g, int x, int y, String value, boolean enabled, Runnable minus, Runnable plus) {
      boolean mh = this.click(x, y, 20, 20, enabled ? minus : () -> {});
      boolean ph = this.click(x + 60, y, 20, 20, enabled ? plus : () -> {});
      HudChrome.smoothBox(g, x, y, 80, 20, 7.0F, 0.5F, bg(WELL), LINE);
      if (mh && enabled) {
         HudChrome.smoothBox(g, x + 1, y + 1, 20, 18, 6.0F, 0.0F, HudChrome.accentFill(0.85F), 0);
      }
      if (ph && enabled) {
         HudChrome.smoothBox(g, x + 59, y + 1, 20, 18, 6.0F, 0.0F, HudChrome.accentFill(0.85F), 0);
      }
      int c = enabled ? TEXT : DIM;
      this.centered(g, "-", x + 11, y + 6, c);
      this.centered(g, "+", x + 69, y + 6, c);
      this.centered(g, value, x + 40, y + 7, c);
   }

   /** Right-aligned pill button ending at {@code right}. */
   private void pill(GuiGraphicsExtractor g, int right, int y, String label, boolean active, Runnable action) {
      int w = Math.max(64, this.textW(label) + 20);
      int x = right - w;
      boolean hover = this.click(x, y, w, 20, action);
      int fill = active ? HudChrome.accentFill(hover ? 1.0F : 0.85F) : (hover ? HudChrome.accentFill(0.85F) : NEUTRAL);
      HudChrome.smoothBox(g, x, y, w, 20, 7.0F, 0.0F, fill, 0);
      this.centered(g, label, x + w / 2, y + 7, active || hover ? this.onAccent() : TEXT);
   }

   // ---------------------------------------------------------------- shared

   private void setScrollArea(int x, int y, int w, int h, int contentH) {
      this.scrollArea[0] = x;
      this.scrollArea[1] = y;
      this.scrollArea[2] = w;
      this.scrollArea[3] = h;
      this.maxScroll = Math.max(0, contentH - h);
      this.scroll = Math.max(0, Math.min(this.maxScroll, this.scroll));
   }

   private void drawScrollbar(GuiGraphicsExtractor g, int x, int y, int h) {
      if (this.maxScroll <= 0) {
         this.bar[2] = 0;
         return;
      }

      int thumb = Math.max(24, h * h / (h + this.maxScroll));
      int ty = y + (int)((long)(h - thumb) * Math.min(this.maxScroll, this.scrollY()) / this.maxScroll);
      // Track + thumb you can grab and drag; wider and brighter while hovered or dragged.
      boolean hot = this.draggingBar || this.mx >= x - 5 && this.mx < x + 9 && this.my >= y && this.my < y + h;
      int bw = hot ? 5 : 3;
      int bx = x - (bw - 3) / 2;
      HudChrome.smoothBox(g, bx, y, bw, h, bw / 2.0F, 0.0F, 0x12FFFFFF, 0);
      HudChrome.smoothBox(g, bx, ty, bw, thumb, bw / 2.0F, 0.0F, hot ? HudChrome.accentBright(1.0F) : HudChrome.accentFill(0.7F), 0);
      this.bar[0] = x;
      this.bar[1] = y;
      this.bar[2] = h;
      this.bar[3] = thumb;
   }

   /** Scroll so the thumb follows the mouse (keeping where on the thumb it was grabbed). */
   private void dragBarTo(double my) {
      int h = this.bar[2];
      int thumb = this.bar[3];
      if (h <= thumb || this.maxScroll <= 0) {
         return;
      }
      double f = (my - this.barGrab - this.bar[1]) / (double)(h - thumb);
      this.scroll = (int)Math.round(Math.max(0.0, Math.min(1.0, f)) * this.maxScroll);
      this.scrollShown = this.scroll;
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

   /** Registers a clickable rect (clipped to the current scissor) and returns whether it is hovered. */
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

   /** Headings in the launcher's display face (Bricolage). */
   private void title(GuiGraphicsExtractor g, String s, int x, int y, int color) {
      g.text(this.font, Component.literal(s).withStyle(Style.EMPTY.withFont(TITLE_FONT)), x, y, color, false);
   }

   /** Text color that reads on the accent (dark on light accents like white or yellow). */
   private int onAccent() {
      int a = ModMenuPrefs.accentArgb();
      float l = ((a >> 16 & 0xFF) * 0.299F + (a >> 8 & 0xFF) * 0.587F + (a & 0xFF) * 0.114F) / 255.0F;
      return l > 0.6F ? 0xFF101014 : 0xFFFFFFFF;
   }

   /** Small iOS-style switch, 30 x 16. */
   private void miniSwitch(GuiGraphicsExtractor g, int x, int y, boolean on) {
      HudChrome.smoothBox(g, x, y, 30, 16, 8.0F, 0.0F, on ? HudChrome.accentFill(0.95F) : 0xFF3A3A44, 0);
      int kx = on ? x + 16 : x + 2;
      HudChrome.smoothBox(g, kx, y + 2, 12, 12, 6.0F, 0.0F, on && this.onAccent() == 0xFF101014 ? 0xFF101014 : 0xFFFFFFFF, 0);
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

   /** Keeps the end of the text visible (for the search box while typing). */
   private String fitTail(String s, int max) {
      String out = s;
      while (out.length() > 1 && this.textW(out) > max) {
         out = out.substring(1);
      }

      return out;
   }

   private static void clearRect(int[] r) {
      r[0] = r[1] = r[2] = r[3] = 0;
   }

   // --------------------------------------------------------------- actions

   private void setView(View v) {
      if (this.view != v) {
         this.view = v;
         lastView = v;
         this.scroll = 0;
         this.contentChanged();
         this.searchFocused = false;
         if (v == View.SHADERS) {
            ShaderPacks.rescan();
         }
      }
   }

   private void setCategory(Category c) {
      if (this.category != c) {
         this.contentChanged();
      }
      this.category = c;
      lastCategory = c;
      this.scroll = 0;
   }

   private int scrollY() {
      return Math.round(this.scrollShown);
   }

   /** Ease the drawn scroll toward the target; frame-rate independent, settles in ~0.2 s. */
   private void advanceScroll() {
      long now = System.nanoTime();
      float dt = this.lastFrameNanos == 0L ? 0.0F : Math.min(0.1F, (now - this.lastFrameNanos) / 1.0E9F);
      this.lastFrameNanos = now;
      float target = this.scroll;
      float k = 1.0F - (float)Math.exp(-11.0F * dt);
      this.scrollShown += (target - this.scrollShown) * k;
      if (Math.abs(target - this.scrollShown) < 0.5F) {
         this.scrollShown = target;
      }
   }

   /** New tab / category: jump to the top and let the content slide in. */
   private void contentChanged() {
      this.scrollShown = 0.0F;
      this.contentChangedAt = System.currentTimeMillis();
   }

   /** Pixels the content still sits below its place (8 px easing to 0 over 180 ms). */
   private float contentSlide() {
      if (this.contentChangedAt == 0L) {
         return 0.0F;
      }
      float t = Math.min(1.0F, (System.currentTimeMillis() - this.contentChangedAt) / 180.0F);
      float u = 1.0F - t;
      return 8.0F * u * u * u;
   }

   private void toggle(Feature f) {
      boolean next = !ModMenuPrefs.on(f.id);
      ModMenuPrefs.setEnabled(f.id, next);
      if (next && "chat_keys".equals(f.id)) {
         ChatKeySounds.preview();
      }

      boolean saving = !next && "replay".equals(f.id) && Replay.recording();
      this.setToast(saving ? "Disabled Replay. " + Replay.stop() : next && "replay".equals(f.id) ? "Enabled Replay. The Record button is at the top of this menu."
         : (next ? "Enabled " : "Disabled ") + f.title + ".");
   }

   private void openHudEditor() {
      if (this.minecraft != null) {
         HudEditController.openFromMenu(this.minecraft);
      }
   }

   private void beginAction(Feature feature) {
      Minecraft mc = this.minecraft;
      if (mc == null) {
         return;
      }

      if (!ModMenuPrefs.on(feature.id)) {
         ModMenuPrefs.setEnabled(feature.id, true);
      }

      switch (feature.action) {
         case LAYOUT -> mc.gui.setScreen(new HudOptionsScreen(this, feature.id, feature.title, feature.desc));
         case SETTINGS -> {
            switch (feature.id) {
               case "crosshair" -> mc.gui.setScreen(new CrosshairSettingsScreen(this));
               case "media_player" -> mc.gui.setScreen(new MediaPlayerScreen(this));
               case "waypoints" -> mc.gui.setScreen(new WaypointSettingsScreen(this));
               case "death_waypoints" -> mc.gui.setScreen(WaypointSettingsScreen.deathsPage(this));
               case "slow_swing" -> mc.gui.setScreen(new SlowSwingSettingsScreen(this));
               case "viewmodel" -> mc.gui.setScreen(new com.xclientviewmodel.ViewModelScreen(this));
               case "fullbright" -> mc.gui.setScreen(new FullbrightSettingsScreen(this));
               case "crystal" -> mc.gui.setScreen(new CrystalSettingsScreen(this));
               case "hit_color" -> mc.gui.setScreen(new ColorPickScreen(this, "Hit Color", ModMenuPrefs.resolveColor(ModuleController.hitColor()),
                  ModuleController::setHitColor));
               case "hitboxes" -> mc.gui.setScreen(new HitboxSettingsScreen(this));
               case "stretched_res" -> mc.gui.setScreen(new StretchSettingsScreen(this));
               case "replay" -> mc.gui.setScreen(Replay.settingsScreen(this));
               case "particle_editor" -> mc.gui.setScreen(new com.xclienthud.particles.ParticleEditorScreen(this));
               case "block_outline" -> mc.gui.setScreen(new ColorPickScreen(this, "Block Outline", ModMenuPrefs.resolveColor(ModuleController.blockOutline()),
                  ModuleController::setBlockOutline));
               case "motionBlur" -> mc.gui.setScreen(EffectSettingsScreen.motionBlur(this));
               case "saturation" -> mc.gui.setScreen(EffectSettingsScreen.saturation(this));
               default -> {
               }
            }
         }
         case NONE -> {
         }
      }
   }

   // ----------------------------------------------------------------- input

   public boolean mouseClicked(MouseButtonEvent event, boolean doubleClick) {
      if (event.button() != InputConstants.MOUSE_BUTTON_LEFT) {
         return super.mouseClicked(event, doubleClick);
      }

      double x = event.x() / this.ui;
      double y = event.y() / this.ui;
      this.searchFocused = false;

      // Scrollbar: grab the thumb, or click the track to jump there.
      if (this.bar[2] > 0 && x >= this.bar[0] - 5 && x < this.bar[0] + 9 && y >= this.bar[1] && y < this.bar[1] + this.bar[2]) {
         int ty = this.bar[1] + (int)((long)(this.bar[2] - this.bar[3]) * Math.min(this.maxScroll, this.scrollY()) / Math.max(1, this.maxScroll));
         this.barGrab = y >= ty && y < ty + this.bar[3] ? y - ty : this.bar[3] / 2.0;
         this.draggingBar = true;
         this.dragBarTo(y);
         return true;
      }

      for (int i = this.clicks.size() - 1; i >= 0; i--) {
         Click c = this.clicks.get(i);
         if (x >= c.x0 && y >= c.y0 && x < c.x1 && y < c.y1) {
            c.action.run();
            return true;
         }
      }

      // Empty part of the header: drag the whole menu.
      if (x >= this.menuX && x < this.menuX + this.menuW && y >= this.menuY && y < this.menuY + HEADER_H) {
         this.movingMenu = true;
         this.moveLastX = x;
         this.moveLastY = y;
      }

      return true;
   }

   public boolean mouseDragged(MouseButtonEvent event, double dx, double dy) {
      double x = event.x() / this.ui;
      double y = event.y() / this.ui;
      if (this.draggingBar) {
         this.dragBarTo(y);
         return true;
      }
      if (this.movingMenu) {
         int ddx = (int)Math.round(x - this.moveLastX);
         int ddy = (int)Math.round(y - this.moveLastY);
         if (ddx != 0 || ddy != 0) {
            offsetX += ddx;
            offsetY += ddy;
            this.moveLastX += ddx;
            this.moveLastY += ddy;
         }
         return true;
      }
      return super.mouseDragged(event, dx, dy);
   }

   public boolean mouseReleased(MouseButtonEvent event) {
      this.draggingBar = false;
      this.movingMenu = false;
      return super.mouseReleased(event);
   }

   public boolean mouseScrolled(double mouseX, double mouseY, double scrollX, double scrollY) {
      int[] a = this.scrollArea;
      double x = mouseX / this.ui;
      double y = mouseY / this.ui;
      if (this.maxScroll > 0 && x >= a[0] && x <= a[0] + a[2] + 8 && y >= a[1] && y <= a[1] + a[3]) {
         this.scroll = Math.max(0, Math.min(this.maxScroll, this.scroll - (int)Math.round(scrollY * 42.0)));
         return true;
      }

      return super.mouseScrolled(mouseX, mouseY, scrollX, scrollY);
   }

   public boolean keyPressed(KeyEvent event) {
      int key = event.key();
      if (this.rebinding) {
         if (key == InputConstants.KEY_ESCAPE) {
            this.rebinding = false;
            this.setToast("Keybind unchanged.");
         } else if (MenuKeyCodes.isKnownGlfw(key)) {
            int uio = MenuKeyCodes.toUiohook(key);
            ModMenuPrefs.setMenuKeycode(uio);
            ModMenuController.syncKeybind();
            this.rebinding = false;
            this.setToast("Menu key set to " + MenuKeyCodes.label(uio) + ".");
         } else {
            this.setToast("Key not supported.");
         }

         return true;
      }

      if (this.view == View.MODS && !this.query.isEmpty()) {
         if (key == InputConstants.KEY_BACKSPACE) {
            ChatKeySounds.tap(true);
            this.query = this.query.substring(0, this.query.length() - 1);
            this.scroll = 0;
            return true;
         }

         if (key == InputConstants.KEY_ESCAPE) {
            this.query = "";
            this.searchFocused = false;
            this.scroll = 0;
            return true;
         }
      }

      if (key == InputConstants.KEY_ESCAPE || key == MenuKeyCodes.toGlfw(ModMenuPrefs.menuKeycode())) {
         this.onClose();
         return true;
      }

      return super.keyPressed(event);
   }

   /** Typing anywhere on the Mods page searches, like Lunar. */
   public boolean charTyped(CharacterEvent event) {
      if (this.view == View.MODS && !this.rebinding && event.isAllowedChatCharacter() && this.query.length() < 32) {
         String ch = event.codepointAsString();
         if (!this.query.isEmpty() || !ch.isBlank()) {
            this.query = this.query + ch;
            this.searchFocused = true;
            ChatKeySounds.tap(false);
            this.scroll = 0;
         }

         return true;
      }

      return super.charTyped(event);
   }

   public void onClose() {
      this.rebinding = false;
      ModMenuController.closeToGame(this.minecraft);
   }

   private void setToast(String text) {
      this.toast = text == null ? "" : text;
      this.toastUntil = System.currentTimeMillis() + 2500L;
   }

   private String activeToast() {
      return !this.toast.isEmpty() && System.currentTimeMillis() <= this.toastUntil ? this.toast : "";
   }

   // ----------------------------------------------------------------- types

   private enum Action {
      LAYOUT,
      SETTINGS,
      NONE;
   }

   private enum View {
      MODS("Modules", "tab_all"),
      SHADERS("Shaders", "shaders"),
      SETTINGS("Settings", "tab_settings");

      final String label;
      final String icon;

      View(String label, String icon) {
         this.label = label;
         this.icon = icon;
      }
   }

   private enum Category {
      ALL("All", "All Modules", "tab_all"),
      FAVORITES("Favorites", "Favorites", "star"),
      VISUALS("Visuals", "Visuals", "tab_visuals"),
      INTERFACE("Interface", "Interface", "tab_hud"),
      ENHANCED("Enhanced Visuals", "Enhanced Visuals", "glass_mode"),
      PVP("PvP", "PvP", "crystal"),
      SOCIAL("Social", "Social", "social"),
      PERFORMANCE("Performance", "Performance", "performance"),
      FONTS("Fonts", "Custom Font", "tab_fonts");

      final String label;
      final String title;
      final String icon;

      Category(String label, String title, String icon) {
         this.label = label;
         this.title = title;
         this.icon = icon;
      }
   }

   private record Feature(String id, String title, String desc, Action action, Category category) {
   }

   private record Click(int x0, int y0, int x1, int y1, Runnable action) {
   }
}
