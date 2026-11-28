package com.xclienthud;

import net.minecraft.client.Minecraft;
import net.minecraft.client.resources.sounds.SimpleSoundInstance;
import net.minecraft.client.resources.sounds.SoundInstance;
import net.minecraft.client.resources.sounds.SoundInstance.Attenuation;
import net.minecraft.resources.Identifier;
import net.minecraft.sounds.SoundEvent;
import net.minecraft.sounds.SoundSource;
import net.minecraft.util.RandomSource;

public final class ChatKeySounds {
   private static final Identifier ID = Identifier.fromNamespaceAndPath("xclienthud", "chat_key");
   private static final RandomSource RNG = RandomSource.create();
   private static long lastAtNs;

   private ChatKeySounds() {
   }

   public static void uiClick() {
      if (ready()) {
         play(SimpleSoundInstance.forUI(SoundEvent.createVariableRangeEvent(ID), 0.98F + RNG.nextFloat() * 0.05F, 0.78F));
      }
   }

   public static void tap(boolean backspace) {
      if (ModMenuPrefs.on("chat_keys")) {
         sound(backspace);
      }
   }

   /** Lets the player hear the sound the moment Chat Keys is switched on. */
   public static void preview() {
      sound(false);
   }

   // Master, not UI: a muted Interface slider should silence menu clicks, not a feature the player turned on.
   private static void sound(boolean backspace) {
      if (ready()) {
         float pitch = backspace ? 0.94F + RNG.nextFloat() * 0.04F : 0.97F + RNG.nextFloat() * 0.06F;
         float volume = backspace ? 0.62F : 0.8F;
         play(new SimpleSoundInstance(ID, SoundSource.MASTER, volume, pitch, RNG, false, 0, Attenuation.NONE, 0.0, 0.0, 0.0, true));
      }
   }

   private static boolean ready() {
      long now = System.nanoTime();
      if (now - lastAtNs < 18000000L) {
         return false;
      }

      lastAtNs = now;
      return true;
   }

   private static void play(SoundInstance sound) {
      Minecraft mc = Minecraft.getInstance();
      if (mc != null && mc.getSoundManager() != null) {
         try {
            mc.getSoundManager().play(sound);
         } catch (Throwable var3) {
         }
      }
   }
}
