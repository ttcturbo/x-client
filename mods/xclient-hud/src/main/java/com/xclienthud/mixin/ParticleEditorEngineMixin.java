package com.xclienthud.mixin;

import com.xclienthud.particles.BlockEffects;
import com.xclienthud.particles.ParticleLevel;
import com.xclienthud.particles.ParticleSettings;
import java.util.concurrent.ThreadLocalRandom;
import net.minecraft.client.particle.Particle;
import net.minecraft.client.particle.ParticleEngine;
import net.minecraft.core.particles.ParticleOptions;
import net.minecraft.core.particles.ParticleTypes;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/**
 * Almost every particle goes through {@code createParticle}, which builds it and then calls
 * {@code add}. A hidden particle is still built (some callers use the returned particle right away,
 * so it must not be null) but is stopped at {@code add}, so it never shows up.
 */
@Mixin(ParticleEngine.class)
public abstract class ParticleEditorEngineMixin {
	/** Whether the createParticle call running right now should be hidden. */
	@Unique
	private boolean xclienthud$hiding;
	/** Set while spawning the extra copies for Full, so the copies don't make copies. */
	@Unique
	private boolean xclienthud$copying;

	@Inject(method = "createParticle", at = @At("HEAD"))
	private void xclienthud$beforeCreate(final ParticleOptions options, final double x, final double y, final double z,
		final double xd, final double yd, final double zd, final CallbackInfoReturnable<Particle> cir) {
		ParticleLevel level = ParticleSettings.get(options.getType());
		if (level == ParticleLevel.FULL && !xclienthud$copying) {
			xclienthud$copying = true;
			try {
				ThreadLocalRandom random = ThreadLocalRandom.current();
				for (int i = 0; i < ParticleLevel.FULL_EXTRA_COPIES; i++) {
					// Nudge each copy a little so they don't all sit on top of each other.
					((ParticleEngine) (Object) this).createParticle(options,
						x + (random.nextDouble() - 0.5) * 0.3, y + (random.nextDouble() - 0.5) * 0.3, z + (random.nextDouble() - 0.5) * 0.3,
						xd * (0.85 + random.nextDouble() * 0.3), yd * (0.85 + random.nextDouble() * 0.3), zd * (0.85 + random.nextDouble() * 0.3));
				}
			} finally {
				xclienthud$copying = false;
			}
		}
		xclienthud$hiding = ParticleSettings.shouldHide(options.getType());
	}

	@Inject(method = "createParticle", at = @At("RETURN"))
	private void xclienthud$afterCreate(final ParticleOptions options, final double x, final double y, final double z,
		final double xd, final double yd, final double zd, final CallbackInfoReturnable<Particle> cir) {
		xclienthud$hiding = false;
	}

	@Inject(method = "tick", at = @At("HEAD"))
	private void xclienthud$resetBlockEffects(final CallbackInfo ci) {
		BlockEffects.reset();
	}

	@Inject(method = "add", at = @At("HEAD"), cancellable = true)
	private void xclienthud$beforeAdd(final Particle particle, final CallbackInfo ci) {
		if (xclienthud$hiding) {
			ci.cancel();
		} else if (BlockEffects.active() && ParticleSettings.shouldHide(ParticleTypes.BLOCK)) {
			// Block breaking bits skip createParticle, so they follow the "Block Bits" setting here.
			ci.cancel();
		}
	}
}
