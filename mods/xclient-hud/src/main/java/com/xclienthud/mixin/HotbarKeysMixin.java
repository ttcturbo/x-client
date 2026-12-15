package com.xclienthud.mixin;

import com.mojang.blaze3d.platform.InputConstants;
import net.minecraft.client.KeyMapping;
import net.minecraft.client.Minecraft;
import net.minecraft.client.player.LocalPlayer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * Hotbar keys switch slot the moment they're pressed, in the order pressed. Vanilla only looks at them once a tick
 * (20 times a second), one press per key, and the highest slot pressed that tick wins, so spamming 1 2 3 could land
 * on the wrong slot or skip presses. The server still gets the final slot on the next tick, like vanilla.
 */
@Mixin(KeyMapping.class)
public abstract class HotbarKeysMixin {
   @Unique
   private static KeyMapping xclienthud$handled;

   @Inject(method = "click", at = @At("HEAD"))
   private static void xclienthud$selectNow(InputConstants.Key key, CallbackInfo ci) {
      xclienthud$handled = null;
      try {
         Minecraft mc = Minecraft.getInstance();
         LocalPlayer player = mc.player;
         if (key == null || player == null || mc.gui.screen() != null || player.isSpectator()) return;
         // creative save / load toolbar (C or X held) stays vanilla
         if (player.hasInfiniteMaterials() && (mc.options.keySaveHotbarActivator.isDown() || mc.options.keyLoadHotbarActivator.isDown())) return;
         KeyMapping[] slots = mc.options.keyHotbarSlots;
         for (int i = 0; i < slots.length; i++) {
            if (key.equals(((KeyMappingAccessor) slots[i]).xclienthud$key())) {
               player.getInventory().setSelectedSlot(i);
               xclienthud$handled = slots[i];
               return;
            }
         }
      } catch (Throwable ignored) {
      }
   }

   /** The press is done, so vanilla's tick must not switch to it again later (that's what jumbled the order). */
   @Inject(method = "click", at = @At("TAIL"))
   private static void xclienthud$dropVanillaClick(InputConstants.Key key, CallbackInfo ci) {
      KeyMapping m = xclienthud$handled;
      xclienthud$handled = null;
      if (m != null) ((KeyMappingAccessor) m).xclienthud$setClickCount(0);
   }
}
