package com.xclienthud;

import com.mojang.blaze3d.platform.InputConstants;

import java.util.ArrayList;
import java.util.List;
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

/**
 * Crystal settings, in two tabs.
 * Look: cage color (presets / RGB / rainbow), glow, core and base, spin speed.
 * Sound: per kind (crystal / anchor) X Client, vanilla or mute; style (soft / classic / vanilla / your .ogg);
 * volume, pitch and test buttons.
 */
public final class CrystalSettingsScreen extends Screen {
   private static final int PAD = 14;
   private static final int TEXT = -592646;
   private static final int MUTE = -6646108;
   private static final int IDLE = 419430399;
   private static final int HOVER = 587202559;
   private static final FontDescription MENU_FONT = new Resource(Identifier.fromNamespaceAndPath("xclienthud", "hud"));
   private static final int[] PRESETS = new int[]{-1, -14494738, -770210, -14498466, -680437, -5745161, -29996, -15658735};
   private static boolean soundTab;
   private final Screen parent;
   private int menuX;
   private int menuY;
   private int menuW;
   private int menuH;
   private final List<Hit> hits = new ArrayList<>();
   private String toast = "";
   private long toastUntil;

   public CrystalSettingsScreen(Screen parent) {
      super(Component.literal("Crystal"));
      this.parent = parent;
   }

   public boolean isPauseScreen() {
      return false;
   }

   protected void init() {
      CrystalSounds.ensureFolder();
   }

   public void extractRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick) {
      this.extractTransparentBackground(g);
      this.hits.clear();
      this.menuW = Math.min(480, Math.max(340, this.width - 40));
      this.menuH = Math.min(400, Math.max(320, this.height - 40));
      this.menuX = (this.width - this.menuW) / 2;
      this.menuY = (this.height - this.menuH) / 2;
      g.fill(0, 0, this.width, this.height, 1073741824);
      HudChrome.roundFill(g, this.menuX, this.menuY, this.menuW, this.menuH, 14, -1206774240);
      int left = this.menuX + PAD;
      int right = this.menuX + this.menuW - PAD;

      this.link(g, "← Back", left, this.menuY + 14, 64, mouseX, mouseY, () -> this.close());
      this.drawText(g, "Crystal", left + 74, this.menuY + 20, TEXT);
      boolean on = ModMenuPrefs.on("crystal");
      this.chip(g, right - 90, this.menuY + 14, 90, on ? "Enabled" : "Disabled", on, mouseX, mouseY, () -> {
         ModMenuPrefs.setEnabled("crystal", !ModMenuPrefs.on("crystal"));
      });

      int tabY = this.menuY + 44;
      this.chip(g, left, tabY, 80, "Look", !soundTab, mouseX, mouseY, () -> soundTab = false);
      this.chip(g, left + 86, tabY, 80, "Sound", soundTab, mouseX, mouseY, () -> soundTab = true);
      int y = tabY + 34;
      if (soundTab) {
         this.soundTab(g, left, right, y, mouseX, mouseY);
      } else {
         this.lookTab(g, left, right, y, mouseX, mouseY);
      }

      if (!this.toast.isBlank() && System.currentTimeMillis() < this.toastUntil) {
         this.drawText(g, this.toast, left, this.menuY + this.menuH - 20, TEXT);
      }
   }

   private void lookTab(GuiGraphicsExtractor g, int left, int right, int y, int mx, int my) {
      int tint = ModMenuPrefs.crystalTintArgb();
      HudChrome.roundFill(g, left, y, 36, 22, 6, tint);
      boolean rainbow = ModMenuPrefs.opt("crystal_rainbow", false);
      this.drawText(g, rainbow ? "Rainbow" : ModMenuPrefs.crystalColor(), left + 44, y + 7, TEXT);
      this.drawText(g, "Cage color", right - this.font.width("Cage color"), y + 7, MUTE);
      y += 30;
      for (int i = 0; i < PRESETS.length; i++) {
         int color = PRESETS[i];
         int px = left + i * 28;
         HudChrome.roundFill(g, px, y, 22, 22, 6, color);
         if (in(px, y, 22, 22, mx, my)) {
            HudChrome.roundFill(g, px, y + 20, 22, 2, 0, -1);
         }
         this.hits.add(new Hit(px, y, 22, 22, () -> {
            ModMenuPrefs.setOpt("crystal_rainbow", false);
            ModMenuPrefs.setCrystalColor(hex(color));
         }));
      }

      y += 30;
      int rgb = ModMenuPrefs.resolveColor(ModMenuPrefs.crystalColor()) & 0xFFFFFF;
      int r = rgb >> 16 & 0xFF;
      int gr = rgb >> 8 & 0xFF;
      int b = rgb & 0xFF;
      this.stepper(g, "Red", String.valueOf(r), right, y, mx, my, () -> this.setRgb(r - 8, gr, b), () -> this.setRgb(r + 8, gr, b));
      y += 24;
      this.stepper(g, "Green", String.valueOf(gr), right, y, mx, my, () -> this.setRgb(r, gr - 8, b), () -> this.setRgb(r, gr + 8, b));
      y += 24;
      this.stepper(g, "Blue", String.valueOf(b), right, y, mx, my, () -> this.setRgb(r, gr, b - 8), () -> this.setRgb(r, gr, b + 8));
      y += 32;

      int w = (right - left - 18) / 4;
      this.toggle(g, left, y, w, "Rainbow", "crystal_rainbow", mx, my);
      this.toggle(g, left + (w + 6), y, w, "Glow", "crystal_glow", mx, my);
      this.toggle(g, left + (w + 6) * 2, y, w, "Show core", "crystal_core", mx, my);
      this.toggle(g, left + (w + 6) * 3, y, w, "Show base", "crystal_base", mx, my);
      y += 32;
      int spin = ModMenuPrefs.crystalSpin();
      this.stepper(g, "Spin speed", spin == 0 ? "Still" : spin + "%", right, y, mx, my,
         () -> ModMenuPrefs.setCrystalInt("crystalSpin", Math.max(0, spin - 25)),
         () -> ModMenuPrefs.setCrystalInt("crystalSpin", Math.min(300, spin + 25)));
      y += 28;
      this.drawText(g, "Glow keeps the cage bright in the dark. Core is the spinning cube inside.", left, y, MUTE);
   }

   private void soundTab(GuiGraphicsExtractor g, int left, int right, int y, int mx, int my) {
      this.kindRow(g, "Crystal sounds", "crystal", left, right, y, mx, my);
      y += 28;
      this.kindRow(g, "Anchor sounds", "anchor", left, right, y, mx, my);
      y += 34;

      this.drawText(g, "Style", left, y + 7, MUTE);
      String style = ModMenuPrefs.crystalSound();
      int sx = left + 70;
      this.chip(g, sx, y, 62, "Soft", "soft".equals(style), mx, my, () -> this.toast(CrystalSounds.useBubble()));
      this.chip(g, sx + 66, y, 66, "Classic", "classic".equals(style), mx, my, () -> this.toast(CrystalSounds.useClassic()));
      this.chip(g, sx + 136, y, 66, "Vanilla", "vanilla".equals(style), mx, my, () -> this.toast(CrystalSounds.useVanilla()));
      this.chip(g, right - 96, y, 96, "Open folder", false, mx, my, () -> {
         CrystalSounds.openFolder();
         this.toast("Drop .ogg files in, then pick them below.");
      });
      y += 32;

      int vol = ModMenuPrefs.crystalVolume();
      this.stepper(g, "Volume", vol + "%", right, y, mx, my,
         () -> ModMenuPrefs.setCrystalInt("crystalVolume", Math.max(10, vol - 10)),
         () -> ModMenuPrefs.setCrystalInt("crystalVolume", Math.min(100, vol + 10)));
      y += 24;
      int pitch = ModMenuPrefs.crystalPitch();
      this.stepper(g, "Pitch", pitch + "%", right, y, mx, my,
         () -> ModMenuPrefs.setCrystalInt("crystalPitch", Math.max(50, pitch - 5)),
         () -> ModMenuPrefs.setCrystalInt("crystalPitch", Math.min(150, pitch + 5)));
      y += 30;

      int tw = (right - left - 12) / 3;
      this.chip(g, left, y, tw, "Test crystal", false, mx, my, () -> this.test("crystal"));
      this.chip(g, left + tw + 6, y, tw, "Test anchor", false, mx, my, () -> this.test("anchor"));
      this.chip(g, left + (tw + 6) * 2, y, tw, "Test charge", false, mx, my, () -> this.test("charge"));
      y += 32;

      List<String> files = CrystalSounds.customFiles();
      String custom = ModMenuPrefs.crystalSoundFile();
      if (files.isEmpty()) {
         this.drawText(g, "Your own crystal sound: drop .ogg files in the folder, then click one here.", left, y, MUTE);
         return;
      }

      int bottom = this.menuY + this.menuH - 26;
      for (String file : files) {
         if (y + 20 > bottom) {
            break;
         }
         boolean picked = "custom".equals(style) && file.equals(custom);
         int fy = y;
         HudChrome.roundFill(g, left, fy, right - left, 20, 7, picked ? HudChrome.accentFill(0.32F) : (in(left, fy, right - left, 20, mx, my) ? HOVER : 352321535));
         this.drawText(g, file, left + 8, fy + 6, TEXT);
         this.hits.add(new Hit(left, fy, right - left, 20, () -> this.toast(CrystalSounds.applyCustom(file))));
         y += 22;
      }
   }

   private void kindRow(GuiGraphicsExtractor g, String label, String kind, int left, int right, int y, int mx, int my) {
      this.drawText(g, label, left, y + 7, MUTE);
      String mode = ModMenuPrefs.popFor(kind);
      int x = right - 3 * 76 + 4;
      this.chip(g, x, y, 72, "X Client", "xclient".equals(mode), mx, my, () -> ModMenuPrefs.setPopFor(kind, "xclient"));
      this.chip(g, x + 76, y, 72, "Vanilla", "vanilla".equals(mode), mx, my, () -> ModMenuPrefs.setPopFor(kind, "vanilla"));
      this.chip(g, x + 152, y, 72, "Mute", "mute".equals(mode), mx, my, () -> ModMenuPrefs.setPopFor(kind, "mute"));
   }

   /** Plays the pop / charge at the player so settings can be heard right away. */
   private void test(String what) {
      Minecraft mc = this.minecraft;
      if (mc == null || mc.player == null || mc.level == null) {
         this.toast("Join a world to test sounds.");
         return;
      }

      String kind = "crystal".equals(what) ? "crystal" : "anchor";
      String mode = CrystalSounds.mode(kind);
      if ("mute".equals(mode)) {
         this.toast("That sound is muted.");
         return;
      }
      if ("vanilla".equals(mode)) {
         this.toast(ModMenuPrefs.on("crystal") ? "That sound is set to vanilla." : "Turn the module on to use X Client sounds.");
         return;
      }

      double x = mc.player.getX();
      double y = mc.player.getEyeY();
      double z = mc.player.getZ();
      if ("crystal".equals(what)) {
         CrystalSounds.play(mc.level, x, y, z);
      } else if ("anchor".equals(what)) {
         CrystalSounds.playAnchor(mc.level, x, y, z);
      } else {
         mc.level.playLocalSound(x, y, z, CrystalSounds.anchorChargeEvent(), net.minecraft.sounds.SoundSource.BLOCKS,
            CrystalSounds.volume(), CrystalSounds.pitch(), false);
      }
   }

   private void toggle(GuiGraphicsExtractor g, int x, int y, int w, String label, String key, int mx, int my) {
      this.chip(g, x, y, w, label, ModMenuPrefs.opt(key, false), mx, my, () -> ModMenuPrefs.setOpt(key, !ModMenuPrefs.opt(key, false)));
   }

   private void stepper(GuiGraphicsExtractor g, String label, String value, int right, int y, int mx, int my, Runnable minus, Runnable plus) {
      int left = this.menuX + PAD;
      int px = right - 28;
      int mxx = right - 110;
      this.drawText(g, label, left, y + 6, MUTE);
      HudChrome.roundFill(g, mxx, y, 28, 20, 7, in(mxx, y, 28, 20, mx, my) ? HudChrome.accentFill(0.28F) : IDLE);
      HudChrome.roundFill(g, px, y, 28, 20, 7, in(px, y, 28, 20, mx, my) ? HudChrome.accentFill(0.28F) : IDLE);
      this.drawText(g, "−", mxx + 10, y + 6, TEXT);
      this.drawText(g, value, mxx + 28 + (px - mxx - 28 - this.font.width(value)) / 2, y + 6, TEXT);
      this.drawText(g, "+", px + 10, y + 6, TEXT);
      this.hits.add(new Hit(mxx, y, 28, 20, minus));
      this.hits.add(new Hit(px, y, 28, 20, plus));
   }

   private void chip(GuiGraphicsExtractor g, int x, int y, int w, String label, boolean on, int mx, int my, Runnable action) {
      HudChrome.roundFill(g, x, y, w, 22, 8, on ? HudChrome.accentFill(0.35F) : (in(x, y, w, 22, mx, my) ? HOVER : IDLE));
      this.drawText(g, label, x + (w - this.font.width(label)) / 2, y + 7, TEXT);
      this.hits.add(new Hit(x, y, w, 22, action));
   }

   private void link(GuiGraphicsExtractor g, String label, int x, int y, int w, int mx, int my, Runnable action) {
      this.drawText(g, label, x + 10, y + 6, in(x, y, w, 22, mx, my) ? TEXT : MUTE);
      this.hits.add(new Hit(x, y, w, 22, action));
   }

   public boolean mouseClicked(MouseButtonEvent event, boolean doubleClick) {
      if (event.button() != InputConstants.MOUSE_BUTTON_LEFT) {
         return super.mouseClicked(event, doubleClick);
      }

      for (Hit hit : List.copyOf(this.hits)) {
         if (in(hit.x, hit.y, hit.w, hit.h, event.x(), event.y())) {
            hit.action.run();
            ChatKeySounds.uiClick();
            return true;
         }
      }

      return true;
   }

   private void close() {
      Minecraft mc = this.minecraft;
      if (mc != null) {
         mc.gui.setScreen(this.parent);
      }
   }

   private void setRgb(int r, int g, int b) {
      r = Math.max(0, Math.min(255, r));
      g = Math.max(0, Math.min(255, g));
      b = Math.max(0, Math.min(255, b));
      ModMenuPrefs.setOpt("crystal_rainbow", false);
      ModMenuPrefs.setCrystalColor(String.format("#%02x%02x%02x", r, g, b));
   }

   private void toast(String text) {
      this.toast = text == null ? "" : text;
      this.toastUntil = System.currentTimeMillis() + 2400L;
   }

   public boolean keyPressed(KeyEvent event) {
      if (event.key() == InputConstants.KEY_ESCAPE) {
         this.close();
         return true;
      }
      return super.keyPressed(event);
   }

   private void drawText(GuiGraphicsExtractor g, String s, int x, int y, int color) {
      g.text(this.font, Component.literal(s).withStyle(Style.EMPTY.withFont(MENU_FONT)), x, y, color, false);
   }

   private static String hex(int argb) {
      return String.format("#%06x", argb & 16777215);
   }

   private static boolean in(int x, int y, int w, int h, double mx, double my) {
      return w > 0 && mx >= x && my >= y && mx < x + w && my < y + h;
   }

   private record Hit(int x, int y, int w, int h, Runnable action) {
   }
}
