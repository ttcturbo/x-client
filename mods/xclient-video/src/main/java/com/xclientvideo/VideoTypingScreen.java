package com.xclientvideo;

import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.CharacterEvent;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.network.chat.Component;
import org.lwjgl.glfw.GLFW;

/**
 * Open while a link is being typed into the player's "Play another video?" box:
 * keeps the cursor free and sends keys to X Client instead of the game.
 */
public class VideoTypingScreen extends Screen {
    final Screen previous;

    public VideoTypingScreen(Screen previous) {
        super(Component.literal("X Client video"));
        this.previous = previous instanceof VideoTypingScreen t ? t.previous : previous;
    }

    @Override
    public boolean keyPressed(KeyEvent e) {
        boolean ctrl = (e.modifiers() & GLFW.GLFW_MOD_CONTROL) != 0;
        boolean shift = (e.modifiers() & GLFW.GLFW_MOD_SHIFT) != 0;
        if (ctrl) {
            switch (e.key()) {
                case GLFW.GLFW_KEY_V -> {
                    JsonObject o = new JsonObject();
                    o.addProperty("t", "paste");
                    o.addProperty("text", Minecraft.getInstance().keyboardHandler.getClipboard());
                    VideoBridge.send(o);
                    return true;
                }
                case GLFW.GLFW_KEY_A -> {
                    VideoBridge.send("selectAll");
                    return true;
                }
                case GLFW.GLFW_KEY_C -> {
                    VideoBridge.send("copy");
                    return true;
                }
                case GLFW.GLFW_KEY_X -> {
                    VideoBridge.send("cut");
                    return true;
                }
                default -> {}
            }
        }
        String name = switch (e.key()) {
            case GLFW.GLFW_KEY_BACKSPACE -> "Backspace";
            case GLFW.GLFW_KEY_DELETE -> "Delete";
            case GLFW.GLFW_KEY_ENTER, GLFW.GLFW_KEY_KP_ENTER -> "Enter";
            case GLFW.GLFW_KEY_ESCAPE -> "Escape";
            case GLFW.GLFW_KEY_TAB -> "Tab";
            case GLFW.GLFW_KEY_LEFT -> "Left";
            case GLFW.GLFW_KEY_RIGHT -> "Right";
            case GLFW.GLFW_KEY_UP -> "Up";
            case GLFW.GLFW_KEY_DOWN -> "Down";
            case GLFW.GLFW_KEY_HOME -> "Home";
            case GLFW.GLFW_KEY_END -> "End";
            default -> null;
        };
        if (name != null) {
            JsonObject o = new JsonObject();
            o.addProperty("t", "key");
            o.addProperty("key", name);
            JsonArray mods = new JsonArray();
            if (shift) mods.add("shift");
            if (ctrl) mods.add("control");
            o.add("modifiers", mods);
            VideoBridge.send(o);
        }
        return true;
    }

    @Override
    public boolean charTyped(CharacterEvent e) {
        JsonObject o = new JsonObject();
        o.addProperty("t", "char");
        o.addProperty("c", e.codepointAsString());
        VideoBridge.send(o);
        return true;
    }

    /** Escape goes to the player (it closes the prompt there), not to this screen. */
    @Override
    public boolean shouldCloseOnEsc() {
        return false;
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
