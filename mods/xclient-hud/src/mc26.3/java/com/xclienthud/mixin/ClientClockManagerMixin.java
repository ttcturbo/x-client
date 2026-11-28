package com.xclienthud.mixin;

import com.xclienthud.InfoTracker;
import com.xclienthud.ModMenuPrefs;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/** Minecraft 26.3: clock time is read from ClientClockManager.ClientClockInstance.totalTicks(). */
@Mixin(targets = "net.minecraft.client.ClientClockManager$ClientClockInstance")
public abstract class ClientClockManagerMixin {
   @Inject(method = "totalTicks", at = @At("HEAD"), cancellable = true)
   private void xclienthud$forceSkyTime(CallbackInfoReturnable<Long> cir) {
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
