package com.xclienthud.mixin;

import com.xclienthud.SkinRefresh;
import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.world.entity.player.PlayerSkin;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

@Mixin(PlayerInfo.class)
public abstract class PlayerInfoMixin {
   @Inject(method = "getSkin", at = @At("RETURN"), cancellable = true)
   private void xclienthud$refreshedSkin(CallbackInfoReturnable<PlayerSkin> cir) {
      PlayerSkin next = SkinRefresh.override((PlayerInfo)(Object)this, (PlayerSkin)cir.getReturnValue());
      if (next != null && next != cir.getReturnValue()) {
         cir.setReturnValue(next);
      }
   }
}
