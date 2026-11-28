package com.xclienthud;

import com.mojang.blaze3d.platform.InputConstants;

import java.util.function.BooleanSupplier;
import java.util.function.Consumer;
import java.util.function.IntConsumer;
import java.util.function.IntFunction;
import java.util.function.IntSupplier;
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
 * Options for a world effect (saturation, motion blur): an on/off bar and one drag slider,
 * in the same look as the right-shift menu. Not a pause screen, so the change is visible live.
 */
public final class EffectSettingsScreen extends Screen {
   private static final int PANEL = 0xF2131317;
   private static final int LINE = 0x1CFFFFFF;
   private static final int TEXT = 0xFFF4F4F7;
   private static final int MUTE = 0xFF8E8E9A;
   private static final int NEUTRAL = 0xFF2A2A33;
   private static final int NEUTRAL_HOVER = 0xFF363641;
   private static final int ON = 0xFF1F9E57;
   private static final int ON_HOVER = 0xFF29B866;
   private static final int OFF = 0xFFAE323A;
   private static final int OFF_HOVER = 0xFFC93D46;
   private static final FontDescription MENU_FONT = new Resource(Identifier.fromNamespaceAndPath("xclienthud", "hud"));

   private final Screen parent;
   private final String icon;
   private final String title;
   private final String desc;
   private final String sliderLabel;
   private final BooleanSupplier enabled;
   private final Consumer<Boolean> setEnabled;
   private final IntSupplier value;
   private final IntConsumer setValue;
   private final int min;
   private final int max;
   private final int defaultValue;
   private final IntFunction<String> format;

   private int x;
   private int y;
   private int w;
   private int h;
   private int trackX;
   private int trackY;
   private int trackW;
   private boolean dragging;

   public EffectSettingsScreen(
      Screen parent,
      String icon,
      String title,
      String desc,
      String sliderLabel,
      BooleanSupplier enabled,
      Consumer<Boolean> setEnabled,
      IntSupplier value,
      IntConsumer setValue,
      int min,
      int max,
      int defaultValue,
      IntFunction<String> format
   ) {
      super(Component.literal(title));
      this.parent = parent;
      this.icon = icon;
      this.title = title;
      this.desc = desc;
      this.sliderLabel = sliderLabel;
      this.enabled = enabled;
      this.setEnabled = setEnabled;
      this.value = value;
      this.setValue = setValue;
      this.min = min;
      this.max = max;
      this.defaultValue = defaultValue;
      this.format = format;
   }

   public static EffectSettingsScreen saturation(Screen parent) {
      return new EffectSettingsScreen(
         parent,
         "saturation",
         "Saturation",
         "Richer, brighter colors. 100% is vanilla.",
         "Saturation",
         () -> ModMenuPrefs.on("saturation"),
         on -> ModMenuPrefs.setEnabled("saturation", on),
         ModMenuPrefs::saturationLevel,
         ModMenuPrefs::setSaturationLevel,
         0,
         20,
         13,
         v -> v * 10 + "%"
      );
   }

   public static EffectSettingsScreen motionBlur(Screen parent) {
      return new EffectSettingsScreen(
         parent,
         "motionBlur",
         "Motion Blur",
         "Smooth trail when you look or move.",
         "Strength",
         ModMenuPrefs::motionBlur,
         ModMenuPrefs::setMotionBlur,
         ModMenuPrefs::motionBlurStrength,
         ModMenuPrefs::setMotionBlurStrength,
         1,
         10,
         5,
         v -> v + " / 10"
      );
   }

   public boolean isPauseScreen() {
      return false;
   }

   private void layout() {
      this.w = Math.min(360, this.width - 24);
      this.h = 176;
      this.x = (this.width - this.w) / 2;
      this.y = (this.height - this.h) / 2;
      this.trackX = this.x + 16;
      this.trackY = this.y + 116;
      this.trackW = this.w - 32;
   }

   public void extractRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick) {
      this.layout();
      // Light dim only, so the effect stays visible while adjusting.
      g.fill(0, 0, this.width, this.height, 0x30000000);
      HudChrome.roundFill(g, this.x + 2, this.y + 4, this.w, this.h, 7, 0x60000000);
      HudChrome.roundPanel(g, this.x, this.y, this.w, this.h, 6, PANEL, LINE);

      boolean backHover = inside(this.x + 10, this.y + 10, 56, 18, mouseX, mouseY);
      HudChrome.roundFill(g, this.x + 10, this.y + 10, 56, 18, 3, backHover ? NEUTRAL_HOVER : NEUTRAL);
      this.text(g, "< Back", this.x + 18, this.y + 15, TEXT);

      MenuIcons.draw(g, this.icon, this.x + 16, this.y + 38, 28);
      this.text(g, this.title, this.x + 52, this.y + 42, TEXT);
      this.text(g, this.desc, this.x + 52, this.y + 54, MUTE);

      boolean on = this.enabled.getAsBoolean();
      int bx = this.x + 16;
      int by = this.y + 76;
      int bw = this.w - 32;
      boolean barHover = inside(bx, by, bw, 20, mouseX, mouseY);
      HudChrome.roundFill(g, bx, by, bw, 20, 3, on ? (barHover ? ON_HOVER : ON) : (barHover ? OFF_HOVER : OFF));
      this.centered(g, on ? "ENABLED" : "DISABLED", bx + bw / 2, by + 6, TEXT);

      int v = this.value.getAsInt();
      int c = on ? TEXT : MUTE;
      this.text(g, this.sliderLabel, this.trackX, this.trackY - 12, c);
      String shown = this.format.apply(v);
      this.text(g, shown, this.trackX + this.trackW - this.textW(shown), this.trackY - 12, c);

      float t = (v - this.min) / (float)(this.max - this.min);
      int fillW = Math.round(this.trackW * t);
      HudChrome.roundFill(g, this.trackX, this.trackY + 4, this.trackW, 6, 3, 0xFF0A0A0D);
      HudChrome.roundFill(g, this.trackX, this.trackY + 4, Math.max(6, fillW), 6, 3, on ? HudChrome.accentFill(1.0F) : 0xFF4A4A55);
      int knobX = this.trackX + fillW - 7;
      boolean knobHover = this.dragging || inside(this.trackX - 7, this.trackY - 2, this.trackW + 14, 18, mouseX, mouseY);
      HudChrome.circle(g, knobX, this.trackY, 14, knobHover ? 0xFFFFFFFF : 0xFFDADAE2);

      boolean resetHover = inside(this.x + this.w - 16 - 60, this.y + this.h - 30, 60, 18, mouseX, mouseY);
      HudChrome.roundFill(g, this.x + this.w - 16 - 60, this.y + this.h - 30, 60, 18, 3, resetHover ? NEUTRAL_HOVER : NEUTRAL);
      this.centered(g, "Reset", this.x + this.w - 16 - 30, this.y + this.h - 25, TEXT);
      this.text(g, "Drag the slider or use arrow keys.", this.x + 16, this.y + this.h - 25, MUTE);
   }

   public boolean mouseClicked(MouseButtonEvent event, boolean doubleClick) {
      if (event.button() != InputConstants.MOUSE_BUTTON_LEFT) {
         return super.mouseClicked(event, doubleClick);
      }

      this.layout();
      double mx = event.x();
      double my = event.y();
      if (inside(this.x + 10, this.y + 10, 56, 18, mx, my)) {
         this.onClose();
      } else if (inside(this.x + 16, this.y + 76, this.w - 32, 20, mx, my)) {
         this.setEnabled.accept(!this.enabled.getAsBoolean());
         ChatKeySounds.uiClick();
      } else if (inside(this.trackX - 7, this.trackY - 2, this.trackW + 14, 18, mx, my)) {
         this.dragging = true;
         this.setFromMouse(mx);
      } else if (inside(this.x + this.w - 16 - 60, this.y + this.h - 30, 60, 18, mx, my)) {
         this.setValue.accept(this.defaultValue);
         ChatKeySounds.uiClick();
      }

      return true;
   }

   public boolean mouseDragged(MouseButtonEvent event, double dragX, double dragY) {
      if (this.dragging) {
         this.setFromMouse(event.x());
         return true;
      }

      return super.mouseDragged(event, dragX, dragY);
   }

   public boolean mouseReleased(MouseButtonEvent event) {
      this.dragging = false;
      return super.mouseReleased(event);
   }

   /** Slider moves turn the effect on, since adjusting a disabled effect shows nothing. */
   private void setFromMouse(double mx) {
      double t = Math.max(0.0, Math.min(1.0, (mx - this.trackX) / this.trackW));
      int next = this.min + (int)Math.round(t * (this.max - this.min));
      if (next != this.value.getAsInt()) {
         this.setValue.accept(next);
      }

      if (!this.enabled.getAsBoolean()) {
         this.setEnabled.accept(true);
      }
   }

   public boolean keyPressed(KeyEvent event) {
      int key = event.key();
      if (key == InputConstants.KEY_LEFT || key == InputConstants.KEY_RIGHT) {
         int next = Math.max(this.min, Math.min(this.max, this.value.getAsInt() + (key == InputConstants.KEY_RIGHT ? 1 : -1)));
         this.setValue.accept(next);
         if (!this.enabled.getAsBoolean()) {
            this.setEnabled.accept(true);
         }

         return true;
      }

      if (key == InputConstants.KEY_ESCAPE) {
         this.onClose();
         return true;
      }

      return super.keyPressed(event);
   }

   public void onClose() {
      if (this.minecraft != null) {
         this.minecraft.gui.setScreen(this.parent);
      }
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

   private static boolean inside(int x, int y, int w, int h, double mx, double my) {
      return mx >= x && my >= y && mx < x + w && my < y + h;
   }
}
