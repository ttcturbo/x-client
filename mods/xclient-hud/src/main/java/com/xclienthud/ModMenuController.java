package com.xclienthud;

import com.mojang.blaze3d.platform.InputConstants;

import com.mojang.blaze3d.platform.InputConstants.Type;
import net.minecraft.client.KeyMapping;
import net.minecraft.client.Minecraft;
import net.minecraft.client.KeyMapping.Category;
import net.minecraft.client.gui.screens.PauseScreen;
import net.minecraft.client.gui.screens.Screen;

public final class ModMenuController {
   public static final KeyMapping MENU_KEY = new KeyMapping("key.xclienthud.menu", Compat.keyboard(), InputConstants.KEY_RSHIFT, Category.MISC);
   private static int boundUio = 54;
   private static long suppressUntilMs;
   private static boolean wasDown;

   private ModMenuController() {
   }

   public static void suppressBriefly() {
      suppressUntilMs = System.currentTimeMillis() + 250L;
   }

   public static void syncKeybind() {
      int uio = ModMenuPrefs.menuKeycode();
      if (uio != boundUio) {
         boundUio = uio;
         int glfw = MenuKeyCodes.toGlfw(uio);
         MENU_KEY.setKey(Compat.keyboard().getOrCreate(glfw));
         KeyMapping.resetMapping();
      }
   }

   public static void open(Minecraft mc) {
      if (mc != null && mc.gui != null) {
         if (com.xclienthud.replay.Replay.openControls(mc)) {
            return;
         }
         Screen current = mc.gui.screen();
         if (current instanceof ModMenuScreen) {
            closeToGame(mc);
         } else if (!(current instanceof HudEditScreen)) {
            mc.gui.setScreen(new ModMenuScreen());
         }
      }
   }

   public static void closeToGame(Minecraft mc) {
      if (mc != null && mc.gui != null) {
         suppressBriefly();
         mc.gui.setScreen(null);
      }
   }

   public static void pollHotkey(Minecraft mc) {
      if (mc != null) {
         syncKeybind();

         while (MENU_KEY.consumeClick()) {
         }

         boolean down = menuKeyDown(mc);
         if (!ModMenuPrefs.on("menu_key")) {
            wasDown = down;
            return;
         }

         Screen screen = mc.gui.screen();
         long now = System.currentTimeMillis();
         if (screen instanceof HudEditScreen
            || screen instanceof ModMenuScreen
            || screen instanceof WaypointSettingsScreen
            || screen instanceof DeathWaypointSettingsScreen
            || screen instanceof CrosshairSettingsScreen
            || screen instanceof SlowSwingSettingsScreen) {
            wasDown = down;
         } else if (screen != null && !(screen instanceof PauseScreen)) {
            wasDown = down;
         } else {
            boolean edge = down && !wasDown;
            wasDown = down;
            if (edge && now >= suppressUntilMs) {
               open(mc);
            }
         }
      }
   }

   public static void tick(Minecraft mc) {
      if (mc != null) {
         ModMenuPrefs.tick();
      }
   }

   private static boolean menuKeyDown(Minecraft mc) {
      try {
         return Compat.isKeyDown(mc, MenuKeyCodes.toGlfw(ModMenuPrefs.menuKeycode()));
      } catch (Throwable t) {
         return false;
      }
   }
}
