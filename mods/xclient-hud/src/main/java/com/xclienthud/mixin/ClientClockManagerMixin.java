package com.xclienthud.mixin;

import com.xclienthud.InfoTracker;
import com.xclienthud.ModMenuPrefs;
import net.minecraft.client.ClientClockManager;
import net.minecraft.core.Holder;
import net.minecraft.world.clock.WorldClock;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

@Mixin(ClientClockManager.class)
public abstract class ClientClockManagerMixin {
   @Inject(method = "getTotalTicks", at = @At("HEAD"), cancellable = true)
   private void xclienthud$forceSkyTime(Holder<WorldClock> clock, CallbackInfoReturnable<Long> cir) {
      if (InfoTracker.readingRealClock()) {
         return;
      }

      if (ModMenuPrefs.on("always_day")) {
         cir.setReturnValue(6000L);
      } else if (ModMenuPrefs.on("always_night")) {
         cir.setReturnValue(18000L);
      }
   }
}
