package com.xclientvideo;

import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.network.chat.Component;

/**
 * Opened by the "Use Video Player" key: an empty screen that only frees the cursor, so the
 * player's controls, drag and resize work exactly as they do over chat or the inventory.
 */
public class VideoInteractScreen extends Screen {
    public VideoInteractScreen() {
        super(Component.translatable("key.xclientvideo.use"));
    }

    @Override
    public boolean keyPressed(KeyEvent e) {
        if (VideoKeys.screenKey(Minecraft.getInstance(), e)) return true;
        return super.keyPressed(e);
    }

    @Override
    public void tick() {
        // The video ended or X Client went away: nothing left to use.
        if (!VideoView.hasVideo()) onClose();
    }

    @Override
    public boolean isPauseScreen() {
        return false;
    }

    @Override
    public void renderBackground(GuiGraphics graphics, int mouseX, int mouseY, float delta) {
        // Keep the world clear behind the player.
    }
}
