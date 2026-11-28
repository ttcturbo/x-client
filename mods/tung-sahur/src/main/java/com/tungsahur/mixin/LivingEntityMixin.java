package com.tungsahur.mixin;

import com.tungsahur.KillEffect;
import net.minecraft.world.entity.LivingEntity;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** The server's death event for an entity (entity event 3), the moment it dies, before it can be removed. */
@Mixin(LivingEntity.class)
public abstract class LivingEntityMixin {
   @Inject(method = "handleEntityEvent(B)V", at = @At("HEAD"))
   private void tungsahur$death(byte id, CallbackInfo ci) {
      LivingEntity self = (LivingEntity)(Object)this;
      if (id == 3 && self.level().isClientSide()) {
         KillEffect.onDeath(self);
      }
   }
}
