package com.xclienthud;

import com.mojang.blaze3d.platform.InputConstants;

import com.mojang.blaze3d.platform.InputConstants.Type;
import net.minecraft.client.KeyMapping;
import net.minecraft.client.Minecraft;
import net.minecraft.client.KeyMapping.Category;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.player.LocalPlayer;

public final class WaypointController {
   public static final KeyMapping ADD_KEY = new KeyMapping("key.xclienthud.waypoint_add", Compat.keyboard(), InputConstants.KEY_B, Category.MISC);
   private static int boundUio = 48;
   private static long toastUntil;
   private static String toast = "";

   private WaypointController() {
   }

   public static void syncKeybind() {
      int uio = WaypointStore.addKeycode();
      if (uio != boundUio) {
         boundUio = uio;
         int glfw = MenuKeyCodes.toGlfw(uio);
         ADD_KEY.setKey(Compat.keyboard().getOrCreate(glfw));
         KeyMapping.resetMapping();
      }
   }

   public static void tick(Minecraft mc) {
      if (mc != null && mc.player != null && mc.level != null) {
         WaypointStore.tick();
         syncKeybind();
         Screen screen = mc.gui.screen();
         if (screen != null) {
            while (ADD_KEY.consumeClick()) {
            }
         } else if (ADD_KEY.consumeClick()) {
            // Waypoints off: the key does nothing (no "enable it first" popup).
            if (ModMenuPrefs.on("waypoints")) {
               quickAdd(mc);
            }
         }

         clearReachedDeaths(mc);
      }
   }

   /** With the option on, a death marker goes away once you walk back to it. */
   private static void clearReachedDeaths(Minecraft mc) {
      LocalPlayer p = mc.player;
      if (!WaypointStore.clearDeathOnReach || p == null || p.isDeadOrDying()) {
         return;
      }

      String dim = WaypointStore.dimensionId(mc);
      long now = System.currentTimeMillis();
      for (Waypoint w : WaypointStore.all()) {
         if (w.death && dim.equals(w.dimension) && now - w.createdAt > 10000L && w.distanceTo(p.getX(), p.getY(), p.getZ()) < 3.0) {
            WaypointStore.delete(w.id);
            setToast("Got back to " + w.name + ". Marker cleared.");
            return;
         }
      }
   }

   public static Waypoint quickAdd(Minecraft mc) {
      LocalPlayer player = mc.player;
      if (player == null) {
         return null;
      }

      Waypoint w = WaypointStore.addAt(player.getX(), player.getY(), player.getZ(), WaypointStore.dimensionId(mc));
      return w;
   }

   public static void setToast(String text) {
      toast = text == null ? "" : text;
      toastUntil = System.currentTimeMillis() + 2500L;
   }

   public static String activeToast() {
      return !toast.isEmpty() && System.currentTimeMillis() <= toastUntil ? toast : "";
   }
}
