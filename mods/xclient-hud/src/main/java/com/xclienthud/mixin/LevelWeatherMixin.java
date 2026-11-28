package com.xclienthud.mixin;

import com.xclienthud.ModMenuPrefs;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.world.level.Level;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/** Clear Weather: the client draws no rain or storm sky. The server's real weather is untouched. */
@Mixin(Level.class)
public abstract class LevelWeatherMixin {
   @Inject(method = "getRainLevel", at = @At("HEAD"), cancellable = true)
   private void xclienthud$clearRain(float partialTick, CallbackInfoReturnable<Float> cir) {
      if ((Object)this instanceof ClientLevel && ModMenuPrefs.on("clear_weather")) {
         cir.setReturnValue(0.0F);
      }
   }

   @Inject(method = "getThunderLevel", at = @At("HEAD"), cancellable = true)
   private void xclienthud$clearThunder(float partialTick, CallbackInfoReturnable<Float> cir) {
      if ((Object)this instanceof ClientLevel && ModMenuPrefs.on("clear_weather")) {
         cir.setReturnValue(0.0F);
      }
   }
}
