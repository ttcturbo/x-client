package com.xclienthud.mixin;

import com.xclienthud.ModMenuPrefs;
import net.minecraft.client.renderer.ScreenEffectRenderer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** No Water Overlay: no dark wobbly texture over your view underwater. */
@Mixin(ScreenEffectRenderer.class)
public abstract class NoWaterOverlayMixin {
   @Inject(method = "submitWater", at = @At("HEAD"), cancellable = true)
   private static void xclienthud$noWaterOverlay(CallbackInfo ci) {
      if (ModMenuPrefs.on("no_water_overlay")) {
         ci.cancel();
      }
   }
}
