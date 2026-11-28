package com.xclientvideo;

import com.mojang.blaze3d.platform.InputConstants;
import net.fabricmc.fabric.api.client.keybinding.v1.KeyBindingHelper;
import net.minecraft.client.KeyMapping;
import net.minecraft.client.Minecraft;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.network.chat.Component;
import net.minecraft.resources.Identifier;
import org.lwjgl.glfw.GLFW;

/**
 * The player's entries in Options → Controls → Key Binds ("X Client Video"):
 *   Show / Hide Video  (V) slides the player off the screen and back; the video keeps playing.
 *   Use Video Player   (B) frees the cursor so the player can be clicked, dragged and resized
 *                          without opening chat or the inventory. Press it again (or Esc) to go back.
 */
public final class VideoKeys {
    private static final KeyMapping.Category CATEGORY =
            KeyMapping.Category.register(Identifier.fromNamespaceAndPath(XClientVideo.MOD_ID, "video"));

    static KeyMapping toggle;
    static KeyMapping use;

    private VideoKeys() {}

    static void register() {
        toggle = KeyBindingHelper.registerKeyBinding(
                new KeyMapping("key.xclientvideo.toggle", InputConstants.Type.KEYSYM, GLFW.GLFW_KEY_V, CATEGORY));
        use = KeyBindingHelper.registerKeyBinding(
                new KeyMapping("key.xclientvideo.use", InputConstants.Type.KEYSYM, GLFW.GLFW_KEY_B, CATEGORY));
    }

    /** In game (no screen open): key mappings only see presses here. */
    static void tick(Minecraft mc) {
        while (toggle.consumeClick()) toggleHidden(mc);
        while (use.consumeClick()) openPlayer(mc);
    }

    /** While {@link VideoInteractScreen} is open, keys go to the screen instead of the mappings. */
    static boolean screenKey(Minecraft mc, KeyEvent e) {
        if (use.matches(e)) {
            mc.setScreen(null);
            return true;
        }
        if (toggle.matches(e)) {
            toggleHidden(mc);
            mc.setScreen(null);
            return true;
        }
        return false;
    }

    private static void toggleHidden(Minecraft mc) {
        if (!VideoView.hasVideo()) {
            nothingPlaying(mc);
            return;
        }
        VideoView.setUserHidden(!VideoView.isUserHidden());
    }

    private static void openPlayer(Minecraft mc) {
        if (!VideoView.hasVideo()) {
            nothingPlaying(mc);
            return;
        }
        VideoView.setUserHidden(false);
        mc.setScreen(new VideoInteractScreen());
    }

    private static void nothingPlaying(Minecraft mc) {
        mc.gui.setOverlayMessage(Component.translatable("xclientvideo.nothing_playing"), false);
    }
}
