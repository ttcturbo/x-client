package com.xclienthud.mixin;

import com.xclienthud.replay.Replay;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.item.component.SwingAnimation;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/** Replays: your own arm swings. */
@Mixin(LivingEntity.class)
public abstract class ReplaySwingMixin {
   @Inject(method = "swing", at = @At("RETURN"))
   private void xclienthud$swing(InteractionHand hand, SwingAnimation animation, boolean self, CallbackInfoReturnable<Boolean> cir) {
      if (cir.getReturnValueZ()) {
         Replay.onSwing((LivingEntity)(Object)this, hand, animation);
      }
   }
}
