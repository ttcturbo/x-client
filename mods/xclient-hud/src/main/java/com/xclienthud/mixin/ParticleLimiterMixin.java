package com.xclienthud.mixin;

import com.xclienthud.ModMenuPrefs;
import net.minecraft.client.particle.Particle;
import net.minecraft.client.particle.ParticleEngine;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Particle Limiter: keeps one particle in three, for clearer fights and more FPS. */
@Mixin(ParticleEngine.class)
public abstract class ParticleLimiterMixin {
   @Unique
   private int xclienthud$counter;

   @Inject(method = "add", at = @At("HEAD"), cancellable = true)
   private void xclienthud$limit(Particle particle, CallbackInfo ci) {
      if (ModMenuPrefs.on("particle_limiter") && ++this.xclienthud$counter % 3 != 0) {
         ci.cancel();
      }
   }
}
