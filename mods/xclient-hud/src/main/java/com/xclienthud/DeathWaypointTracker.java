package com.xclienthud;

import net.minecraft.client.Minecraft;
import net.minecraft.client.player.LocalPlayer;

public final class DeathWaypointTracker {
   private static boolean wasDead;
   private static long lastDeathAt;
   private static String lastDeathKey = "";

   private DeathWaypointTracker() {
   }

   public static void tick(Minecraft mc) {
      if (mc != null && mc.player != null && mc.level != null) {
         WaypointStore.tick();
         LocalPlayer player = mc.player;
         boolean dead = player.isDeadOrDying() || player.getHealth() <= 0.0F;
         if (dead) {
            // Always saved, even with Death Waypoint off, so you can still find where you died
            // (Right Shift > Waypoints > Deaths). The switch only decides whether it's drawn in the world.
            if (!wasDead) {
               long now = System.currentTimeMillis();
               String key = WaypointStore.dimensionId(mc) + ":" + Math.round(player.getX()) + "," + Math.round(player.getY()) + "," + Math.round(player.getZ());
               if (!key.equals(lastDeathKey) || now - lastDeathAt > 2500L) {
                  WaypointStore.addDeathAt(player.getX(), player.getY(), player.getZ(), WaypointStore.dimensionId(mc));
                  lastDeathKey = key;
                  lastDeathAt = now;
               }
            }

            wasDead = true;
         } else {
            wasDead = false;
         }
      } else {
         wasDead = false;
      }
   }
}
