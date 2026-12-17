package com.xclienthud;

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardOpenOption;
import java.time.LocalTime;
import net.minecraft.client.Minecraft;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.core.component.DataComponents;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;

/**
 * Shows your own totem pop when a server uses your totem and plays its sound but never sends the pop event that
 * starts vanilla's animation. Also writes what arrives to logs/totem-pop.log, only while a file named
 * totem-debug exists in the game folder.
 */
public final class TotemPop {
   private static final int NEVER = -1000;
   private static int now;
   private static int heardAt = NEVER;
   private static int usedAt = NEVER;
   private static int shownAt = NEVER;
   private static int frames;
   private static String drawn = "";
   private static boolean wasActive;
   private static int lastSlot = -1;
   private static ItemStack lastMain = ItemStack.EMPTY;
   private static ItemStack lastOff = ItemStack.EMPTY;
   private static LocalPlayer lastPlayer;
   private static Boolean debug;

   private TotemPop() {
   }

   private static boolean totem(ItemStack stack) {
      return stack.is(Items.TOTEM_OF_UNDYING) || stack.has(DataComponents.DEATH_PROTECTION);
   }

   public static void event(Entity entity, byte id) {
      if (id == 35) {
         log("event 35 for " + who(entity));
      }
   }

   public static void sound(String path, double distance, boolean self) {
      if (path.contains("totem")) {
         log("sound packet " + path + " distance=" + Math.round(distance * 10) / 10.0 + " self=" + self);
         if (self || distance < 3.0) {
            heardAt = now;
         }
      }
   }

   public static void particles(String name, double distance) {
      if (name.contains("totem")) {
         log("particle packet " + name + " distance=" + Math.round(distance * 10) / 10.0);
      }
   }

   public static void shown(ItemStack stack) {
      shownAt = now;
      frames = 0;
      Minecraft mc = Minecraft.getInstance();
      log("animation started item=" + stack + " model=" + stack.get(DataComponents.ITEM_MODEL) + " camera=" + mc.options.getCameraType()
         + " hudHidden=" + mc.gui.hud.isHidden() + " screen=" + mc.gui.screen());
   }

   public static void reset() {
      if (wasActive) {
         log("animation reset early");
      }
   }

   public static void drew(boolean empty, Object box) {
      frames++;
      if (debugOn()) {
         drawn = "empty=" + empty + " box=" + box;
      }
   }

   public static void tick(Minecraft mc) {
      now++;
      LocalPlayer player = mc.player;
      if (player == null) {
         lastPlayer = null;
         return;
      }
      ItemStack main = player.getMainHandItem();
      ItemStack off = player.getOffhandItem();
      int slot = player.getInventory().getSelectedSlot();
      if (player == lastPlayer && mc.gui.screen() == null) {
         boolean usedOff = totem(lastOff) && !totem(off) && !totem(main);
         boolean usedMain = slot == lastSlot && totem(lastMain) && !totem(main) && !totem(off);
         boolean swapped = totem(lastOff) && totem(main) || totem(lastMain) && totem(off);
         if (usedOff || usedMain) {
            usedAt = now;
         }
         if (totem(lastOff) && !totem(off) || slot == lastSlot && totem(lastMain) && !totem(main)) {
            log("totem left " + (totem(lastOff) && !totem(off) ? "off hand" : "main hand") + " swapped=" + swapped + " hp=" + player.getHealth());
         }
      }
      lastPlayer = player;
      lastMain = main.copy();
      lastOff = off.copy();
      lastSlot = slot;

      boolean active = player.itemActivation().isActive();
      if (wasActive && !active) {
         log("animation over, drawn on " + frames + " frames, " + drawn);
      }
      wasActive = active;

      // the sound and the used totem came together but no pop event did: start the animation ourselves
      int last = Math.max(heardAt, usedAt);
      if (Math.abs(heardAt - usedAt) <= 5 && heardAt != NEVER && usedAt != NEVER && now - last >= 2) {
         boolean missing = last - shownAt > 12;
         heardAt = NEVER;
         usedAt = NEVER;
         if (missing) {
            log("no pop event from the server, showing the animation");
            player.displayItemActivation(new ItemStack(Items.TOTEM_OF_UNDYING));
         }
      }
   }

   private static String who(Entity entity) {
      Minecraft mc = Minecraft.getInstance();
      return entity == null ? "nobody" : entity == mc.player ? "you" : "another " + entity.getType().toShortString();
   }

   private static boolean debugOn() {
      if (debug == null) {
         debug = Files.exists(Minecraft.getInstance().gameDirectory.toPath().resolve("totem-debug"));
      }
      return debug;
   }

   private static void log(String line) {
      if (!debugOn()) {
         return;
      }
      try {
         Path file = Minecraft.getInstance().gameDirectory.toPath().resolve("logs").resolve("totem-pop.log");
         Files.writeString(file, LocalTime.now().withNano(LocalTime.now().getNano() / 1000000 * 1000000) + " t" + now + " " + line + "\n",
            StandardCharsets.UTF_8, StandardOpenOption.CREATE, StandardOpenOption.APPEND);
      } catch (Exception e) {
         debug = false;
      }
   }
}
