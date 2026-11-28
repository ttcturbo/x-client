package com.xclienthud;

import java.nio.file.Files;
import java.nio.file.Path;
import net.minecraft.client.Minecraft;

public final class TotemReload {
   private static final long CHECK_MS = 1200L;
   private static long lastCheckAt;
   private static long lastMtime = Long.MIN_VALUE;
   private static boolean seen;

   private TotemReload() {
   }

   public static void tick(Minecraft mc) {
      if (mc != null) {
         long now = System.currentTimeMillis();
         if (now - lastCheckAt >= 1200L) {
            lastCheckAt = now;
            Path file = ModMenuPrefs.xclientDir().resolve("totem-reload.json");
            if (Files.exists(file)) {
               long mtime;
               try {
                  mtime = Files.getLastModifiedTime(file).toMillis();
               } catch (Exception ignored) {
                  return;
               }

               if (!seen) {
                  seen = true;
                  lastMtime = mtime;
               } else if (mtime > lastMtime) {
                  lastMtime = mtime;

                  try {
                     mc.reloadResourcePacks();
                  } catch (Throwable var7) {
                  }
               }
            }
         }
      }
   }
}
