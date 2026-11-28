package com.xclientviewmodel.mixin;

import com.xclientviewmodel.ViewModelConfig;
import net.minecraft.client.Minecraft;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.item.component.SwingAnimation;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/** Swing speed only changes your own hand, never other players (Minecraft 26.3 swing durations). */
@Mixin(LivingEntity.class)
public abstract class LivingEntityMixin {
    @Inject(method = "getModifiedSwingDuration", at = @At("RETURN"), cancellable = true)
    private void xcvm$swingSpeed(SwingAnimation animation, CallbackInfoReturnable<Integer> cir) {
        int extra = ViewModelConfig.get().swingSpeed;
        if (extra == 0 || (Object) this != Minecraft.getInstance().player) return;
        cir.setReturnValue(Math.max(1, cir.getReturnValue() + extra));
    }
}
