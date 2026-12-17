package com.xclienthud.mixin;

import com.xclienthud.TotemPop;
import net.minecraft.client.Minecraft;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.world.item.ItemStack;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(LocalPlayer.class)
public abstract class TotemPlayerMixin {
   @Inject(method = "displayItemActivation", at = @At("HEAD"))
   private void xclienthud$popShown(ItemStack stack, CallbackInfo ci) {
      TotemPop.shown(stack);
   }

   @Inject(method = "resetItemActivation", at = @At("HEAD"))
   private void xclienthud$popReset(CallbackInfo ci) {
      TotemPop.reset();
   }
}
