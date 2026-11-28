package com.xclienthud.mixin;

import com.xclienthud.ModMenuPrefs;
import net.minecraft.client.Camera;
import net.minecraft.client.DeltaTracker;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.renderer.fog.FogData;
import net.minecraft.client.renderer.fog.FogRenderer;
import net.minecraft.world.effect.MobEffects;
import net.minecraft.world.level.material.FogType;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/** No Fog: removes the distance and weather fog in open air (water, lava and blindness keep theirs). */
@Mixin(FogRenderer.class)
public abstract class NoFogMixin {
   @Shadow
   protected abstract FogType getFogType(Camera camera);

   @Inject(method = "setupFog", at = @At("RETURN"))
   private void xclienthud$noFog(Camera camera, int renderDistance, DeltaTracker delta, float darken, ClientLevel level, CallbackInfoReturnable<FogData> cir) {
      if (!ModMenuPrefs.on("no_fog") || this.getFogType(camera) != FogType.NONE) {
         return;
      }
      Minecraft mc = Minecraft.getInstance();
      if (mc.player != null && (mc.player.hasEffect(MobEffects.BLINDNESS) || mc.player.hasEffect(MobEffects.DARKNESS))) {
         return;
      }
      FogData fog = cir.getReturnValue();
      fog.environmentalStart = 1.0E6F;
      fog.environmentalEnd = 1.0E6F + 1.0F;
      fog.renderDistanceStart = 1.0E6F;
      fog.renderDistanceEnd = 1.0E6F + 1.0F;
   }
}
