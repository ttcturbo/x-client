package com.xclienthud;

import com.mojang.blaze3d.platform.InputConstants;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.network.chat.Component;

/**
 * "Use player" from the Media Player menu: an empty screen that only frees the cursor, so the player's controls,
 * drag and resize work exactly as they do over chat. Esc goes back to the game.
 */
public class MediaInteractScreen extends Screen {
   public MediaInteractScreen() {
      super(Component.literal("Media Player"));
   }

   @Override
   public boolean keyPressed(KeyEvent e) {
      if (e.key() == InputConstants.KEY_ESCAPE) {
         this.onClose();
         return true;
      }
      return super.keyPressed(e);
   }

   @Override
   public void tick() {
      // The video ended or X Client went away: nothing left to use.
      if (!MediaView.hasVideo()) {
         this.onClose();
      }
   }

   @Override
   public boolean isPauseScreen() {
      return false;
   }

   @Override
   public void extractBackground(GuiGraphicsExtractor graphics, int mouseX, int mouseY, float delta) {
      // Keep the world clear behind the player.
   }
}
