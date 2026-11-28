package com.xclienthud.mixin;

import com.xclienthud.ModMenuPrefs;
import net.minecraft.client.Camera;
import net.minecraft.client.DeltaTracker;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.renderer.fog.FogData;
import net.minecraft.client.renderer.fog.environment.WaterFogEnvironment;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Clear Water: see much further underwater. */
@Mixin(WaterFogEnvironment.class)
public abstract class ClearWaterMixin {
   @Inject(method = "setupFog", at = @At("TAIL"))
   private void xclienthud$clearWater(FogData fog, Camera camera, ClientLevel level, float renderDistance, DeltaTracker delta, CallbackInfo ci) {
      if (ModMenuPrefs.on("clear_water")) {
         float far = Math.max(fog.environmentalEnd * 4.0F, Math.max(96.0F, renderDistance * 0.9F));
         fog.environmentalStart = -8.0F;
         fog.environmentalEnd = far;
         fog.skyEnd = Math.max(fog.skyEnd, far);
         fog.cloudEnd = Math.max(fog.cloudEnd, far);
      }
   }
}
