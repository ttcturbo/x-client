package com.xclienthud.mixin;

import com.xclienthud.particles.BlockEffects;
import com.xclienthud.particles.ParticleLevel;
import com.xclienthud.particles.ParticleSettings;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.core.BlockPos;
import net.minecraft.core.particles.ParticleTypes;
import net.minecraft.world.level.block.state.BlockState;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * Breaking a block (and the cracks while you mine it) adds its bits straight to the particle
 * engine, skipping createParticle. While these run, {@link ParticleEditorEngineMixin} treats every
 * particle added as a "Block Bits" particle.
 */
@Mixin(ClientLevel.class)
public abstract class ParticleEditorLevelMixin {
	@Unique
	private boolean xclienthud$repeating;

	@Inject(method = "addDestroyBlockEffect", at = @At("HEAD"))
	private void xclienthud$beforeDestroy(final BlockPos pos, final BlockState state, final CallbackInfo ci) {
		BlockEffects.enter();
	}

	@Inject(method = "addDestroyBlockEffect", at = @At("RETURN"))
	private void xclienthud$afterDestroy(final BlockPos pos, final BlockState state, final CallbackInfo ci) {
		BlockEffects.exit();
		if (ParticleSettings.get(ParticleTypes.BLOCK) == ParticleLevel.FULL && !xclienthud$repeating) {
			xclienthud$repeating = true;
			try {
				for (int i = 0; i < ParticleLevel.FULL_EXTRA_COPIES; i++) {
					((ClientLevel) (Object) this).addDestroyBlockEffect(pos, state);
				}
			} finally {
				xclienthud$repeating = false;
			}
		}
	}

	// Called addBreakingBlockEffect up to 26.2; 26.3 split the particles out into addBreakingParticles.
	@Inject(method = {"addBreakingBlockEffect", "addBreakingParticles"}, at = @At("HEAD"), require = 0)
	private void xclienthud$beforeCrack(final CallbackInfo ci) {
		BlockEffects.enter();
	}

	@Inject(method = {"addBreakingBlockEffect", "addBreakingParticles"}, at = @At("RETURN"), require = 0)
	private void xclienthud$afterCrack(final CallbackInfo ci) {
		BlockEffects.exit();
	}
}
