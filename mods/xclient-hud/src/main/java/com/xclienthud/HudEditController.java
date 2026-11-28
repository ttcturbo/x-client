package com.xclienthud;

import com.mojang.blaze3d.platform.InputConstants;
import com.mojang.blaze3d.platform.InputConstants.Type;
import net.minecraft.client.KeyMapping;
import net.minecraft.client.Minecraft;
import net.minecraft.client.KeyMapping.Category;
import net.minecraft.client.gui.screens.Screen;

public final class HudEditController {
   public static final KeyMapping EDIT_KEY = new KeyMapping("key.xclienthud.edit", Compat.keyboard(), InputConstants.UNKNOWN.getValue(), Category.MISC);
   private static boolean wasAdjusting;
   private static long suppressOpenUntilMs;
   private static boolean closingLocally;
   private static boolean returnToMenu;
   private static boolean returnToPause;

   private HudEditController() {
   }

   public static void markClosedLocally() {
      closingLocally = true;
      suppressOpenUntilMs = System.currentTimeMillis() + 750L;
   }

   public static boolean shouldReturnToMenu() {
      return returnToMenu;
   }

   public static boolean shouldReturnToPause() {
      return returnToPause;
   }

   public static void clearReturnToMenu() {
      returnToMenu = false;
      returnToPause = false;
   }

   public static void tick(Minecraft mc) {
      if (mc != null && mc.player != null && mc.level != null) {
         ModMenuPrefs.tick();
         boolean adjusting = ModMenuPrefs.adjusting();
         Screen current = mc.gui.screen();
         boolean editing = current instanceof HudEditScreen;
         long now = System.currentTimeMillis();
         if (EDIT_KEY.consumeClick() && !editing && now >= suppressOpenUntilMs) {
            returnToMenu = false;
            returnToPause = false;
            open(mc);
            wasAdjusting = true;
         } else {
            if (adjusting && !wasAdjusting && !editing && !(current instanceof CrosshairSettingsScreen) && now >= suppressOpenUntilMs && !closingLocally) {
               String target = ModMenuPrefs.adjustTarget();
               if ("crosshair".equalsIgnoreCase(target)) {
                  if (!(current instanceof CrosshairSettingsScreen)) {
                     ModMenuController.suppressBriefly();
                     mc.gui.setScreen(new CrosshairSettingsScreen(null));
                  }
               } else {
                  open(mc);
               }
            } else if (!adjusting && wasAdjusting && (editing || current instanceof CrosshairSettingsScreen)) {
               closingLocally = true;
               suppressOpenUntilMs = now + 750L;
               returnToMenu = false;
               mc.gui.setScreen(null);
            }

            if (!adjusting) {
               closingLocally = false;
            }

            wasAdjusting = adjusting;
         }
      }
   }

   public static void open(Minecraft mc) {
      if (mc != null && mc.player != null) {
         if (!(mc.gui.screen() instanceof HudEditScreen)) {
            closingLocally = false;
            ModMenuPrefs.setAdjusting(true);
            wasAdjusting = true;
            mc.gui.setScreen(new HudEditScreen());
         }
      }
   }

   /** From the Esc menu: Done goes back there, not to the Right Shift menu. */
   public static void openFromPause(Minecraft mc) {
      openFromMenu(mc);
      returnToMenu = false;
      returnToPause = true;
   }

   public static void openFromMenu(Minecraft mc) {
      if (mc != null && mc.player != null) {
         returnToMenu = true;
         returnToPause = false;
         closingLocally = false;
         ModMenuPrefs.setAdjusting(true);
         wasAdjusting = true;
         ModMenuController.suppressBriefly();
         mc.gui.setScreen(new HudEditScreen());
      }
   }
}
