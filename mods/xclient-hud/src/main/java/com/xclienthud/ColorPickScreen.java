package com.xclienthud;

import com.mojang.blaze3d.platform.InputConstants;
import java.util.function.Consumer;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.CharacterEvent;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.client.input.MouseButtonEvent;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.FontDescription.Resource;
import net.minecraft.network.chat.Style;
import net.minecraft.resources.Identifier;

/** A module's color on its own: the color wheel + hex code, centered over the game. */
public final class ColorPickScreen extends Screen {
   private static final Style FONT = Style.EMPTY.withFont(new Resource(Identifier.fromNamespaceAndPath("xclienthud", "menu")));
   private final Screen parent;
   private final String heading;
   private final int startRgb;
   private final Consumer<String> onChange;
   private ColorWheelPopup picker;

   public ColorPickScreen(Screen parent, String heading, int startRgb, Consumer<String> onChange) {
      super(Component.literal(heading));
      this.parent = parent;
      this.heading = heading;
      this.startRgb = startRgb;
      this.onChange = onChange;
   }

   protected void init() {
      Compat.textInput(this.minecraft, this, true);
      if (this.picker == null) {
         this.picker = new ColorWheelPopup(this.heading, this.startRgb, this.font, FONT, this.onChange);
      }
      this.picker.place((this.width - ColorWheelPopup.W) / 2, (this.height - ColorWheelPopup.H) / 2, 0, 0, this.width, this.height);
   }

   public void removed() {
      Compat.textInput(this.minecraft, this, false);
      super.removed();
   }

   public boolean isPauseScreen() {
      return false;
   }

   public void extractRenderState(GuiGraphicsExtractor g, int mouseX, int mouseY, float partialTick) {
      this.extractTransparentBackground(g);
      g.fill(0, 0, this.width, this.height, 0x55000000);
      this.picker.render(g, mouseX, mouseY);
   }

   public boolean mouseClicked(MouseButtonEvent event, boolean doubleClick) {
      if (event.button() != InputConstants.MOUSE_BUTTON_LEFT) {
         return true;
      }
      if (!this.picker.contains(event.x(), event.y()) || !this.picker.mouseClicked(event.x(), event.y())) {
         this.onClose();
      }
      return true;
   }

   public boolean mouseDragged(MouseButtonEvent event, double dx, double dy) {
      if (this.picker.isDragging()) {
         this.picker.drag(event.x(), event.y());
      }
      return true;
   }

   public boolean mouseReleased(MouseButtonEvent event) {
      this.picker.release();
      return true;
   }

   public boolean keyPressed(KeyEvent event) {
      if (!this.picker.keyPressed(event.key(), event.modifiers())) {
         this.onClose();
      }
      return true;
   }

   public boolean charTyped(CharacterEvent event) {
      for (char c : event.codepointAsString().toCharArray()) {
         this.picker.typed(c);
      }
      return true;
   }

   public void onClose() {
      if (this.minecraft != null) {
         this.minecraft.gui.setScreen(this.parent);
      }
   }
}
