package com.xclienthud.mixin;

import com.xclienthud.ModMenuPrefs;
import net.minecraft.client.player.AbstractClientPlayer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/** No FOV Effects: sprinting, speed potions and bows no longer zoom the camera in or out. */
@Mixin(AbstractClientPlayer.class)
public abstract class AbstractClientPlayerMixin {
   @Inject(method = "getFieldOfViewModifier", at = @At("HEAD"), cancellable = true)
   private void xclienthud$noFovEffects(boolean firstPerson, float effectScale, CallbackInfoReturnable<Float> cir) {
      if (ModMenuPrefs.on("no_fov_effects")) {
         cir.setReturnValue(1.0F);
      }
   }
}
