package com.xclienthud.mixin;

import com.xclienthud.TotemPop;
import net.minecraft.client.Minecraft;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(Minecraft.class)
public abstract class TotemTickMixin {
   @Inject(method = "tick", at = @At("TAIL"))
   private void xclienthud$totemTick(CallbackInfo ci) {
      TotemPop.tick((Minecraft)(Object)this);
   }
}
