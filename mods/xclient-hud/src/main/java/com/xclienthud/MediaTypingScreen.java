package com.xclienthud;

import com.google.gson.JsonArray;
import com.google.gson.JsonObject;
import com.mojang.blaze3d.platform.InputConstants;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.input.CharacterEvent;
import net.minecraft.client.input.KeyEvent;
import net.minecraft.network.chat.Component;

/**
 * Open while a link is being typed into the player's own box: keeps the cursor free and sends keys to X Client
 * instead of the game. Key codes and modifiers come from InputConstants, so they are right on 26.2 (GLFW) and 26.3 (SDL).
 */
public class MediaTypingScreen extends Screen {
   final Screen previous;

   public MediaTypingScreen(Screen previous) {
      super(Component.literal("X Client media player"));
      this.previous = previous instanceof MediaTypingScreen t ? t.previous : previous;
   }

   protected void init() {
      super.init();
      Compat.textInput(this.minecraft, this, true);
   }

   public void removed() {
      Compat.textInput(this.minecraft, this, false);
      super.removed();
   }

   @Override
   public boolean keyPressed(KeyEvent e) {
      boolean ctrl = (e.modifiers() & InputConstants.MOD_CONTROL) != 0;
      boolean shift = (e.modifiers() & InputConstants.MOD_SHIFT) != 0;
      int key = e.key();
      if (ctrl) {
         if (key == InputConstants.KEY_V) {
            JsonObject o = new JsonObject();
            o.addProperty("t", "paste");
            o.addProperty("text", Minecraft.getInstance().keyboardHandler.getClipboard());
            MediaBridge.send(o);
            return true;
         }
         if (key == InputConstants.KEY_A) {
            MediaBridge.send("selectAll");
            return true;
         }
         if (key == InputConstants.KEY_C) {
            MediaBridge.send("copy");
            return true;
         }
         if (key == InputConstants.KEY_X) {
            MediaBridge.send("cut");
            return true;
         }
      }
      String name = null;
      if (key == InputConstants.KEY_BACKSPACE) {
         name = "Backspace";
      } else if (key == InputConstants.KEY_DELETE) {
         name = "Delete";
      } else if (key == InputConstants.KEY_RETURN || key == InputConstants.KEY_NUMPADENTER) {
         name = "Enter";
      } else if (key == InputConstants.KEY_ESCAPE) {
         name = "Escape";
      } else if (key == InputConstants.KEY_TAB) {
         name = "Tab";
      } else if (key == InputConstants.KEY_LEFT) {
         name = "Left";
      } else if (key == InputConstants.KEY_RIGHT) {
         name = "Right";
      } else if (key == InputConstants.KEY_UP) {
         name = "Up";
      } else if (key == InputConstants.KEY_DOWN) {
         name = "Down";
      } else if (key == InputConstants.KEY_HOME) {
         name = "Home";
      } else if (key == InputConstants.KEY_END) {
         name = "End";
      }
      if (name != null) {
         JsonObject o = new JsonObject();
         o.addProperty("t", "key");
         o.addProperty("key", name);
         JsonArray mods = new JsonArray();
         if (shift) {
            mods.add("shift");
         }
         if (ctrl) {
            mods.add("control");
         }
         o.add("modifiers", mods);
         MediaBridge.send(o);
      }
      return true;
   }

   @Override
   public boolean charTyped(CharacterEvent e) {
      JsonObject o = new JsonObject();
      o.addProperty("t", "char");
      o.addProperty("c", e.codepointAsString());
      MediaBridge.send(o);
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
   public void extractBackground(GuiGraphicsExtractor graphics, int mouseX, int mouseY, float delta) {
      // Keep the world clear behind the player.
   }
}
