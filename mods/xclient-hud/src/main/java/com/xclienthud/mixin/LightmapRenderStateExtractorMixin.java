package com.xclienthud.mixin;

import com.xclienthud.ModMenuPrefs;
import net.minecraft.client.renderer.LightmapRenderStateExtractor;
import net.minecraft.client.renderer.state.LightmapRenderState;
import org.joml.Vector3f;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(LightmapRenderStateExtractor.class)
public abstract class LightmapRenderStateExtractorMixin {
   @Shadow
   private boolean needsUpdate;

   @Inject(method = "extract", at = @At("HEAD"))
   private void xclienthud$forceLightmapUpdate(LightmapRenderState state, float partialTick, CallbackInfo ci) {
      if (ModMenuPrefs.on("fullbright")) {
         this.needsUpdate = true;
      }
   }

   @Inject(method = "extract", at = @At("RETURN"))
   private void xclienthud$fullbright(LightmapRenderState state, float partialTick, CallbackInfo ci) {
      if (state != null && ModMenuPrefs.on("fullbright")) {
         float t = ModMenuPrefs.fullbrightStrength() / 20.0F;
         float ambient = 0.18F + t * 0.82F;
         state.ambientColor = new Vector3f(ambient, ambient * 0.96F, ambient * 0.9F);
         float nv = 0.35F + t * 0.65F;
         state.nightVisionEffectIntensity = Math.max(state.nightVisionEffectIntensity, nv);
         state.nightVisionColor = new Vector3f(1.0F, 0.94F + t * 0.04F, 0.86F + t * 0.08F);
         state.blockFactor = Math.max(state.blockFactor, 1.15F + t * 0.85F);
         state.skyFactor = Math.max(state.skyFactor, 1.0F + t * 0.35F);
         state.brightness = Math.max(state.brightness, 0.55F + t * 0.45F);
         if (state.blockLightTint != null) {
            float r = Math.min(1.2F, state.blockLightTint.x() * (1.0F + t * 0.25F));
            float g = Math.min(1.15F, state.blockLightTint.y() * (1.0F + t * 0.18F));
            float b = Math.min(1.1F, state.blockLightTint.z() * (1.0F + t * 0.1F));
            state.blockLightTint = new Vector3f(r, g, b);
         }

         if (state.skyLightColor != null) {
            float r = Math.min(1.25F, state.skyLightColor.x() * (1.0F + t * 0.2F));
            float g = Math.min(1.2F, state.skyLightColor.y() * (1.0F + t * 0.15F));
            float b = Math.min(1.15F, state.skyLightColor.z() * (1.0F + t * 0.12F));
            state.skyLightColor = new Vector3f(r, g, b);
         }

         state.darknessEffectScale = 0.0F;
         state.bossOverlayWorldDarkening = 0.0F;
         state.needsUpdate = true;
      }
   }
}
