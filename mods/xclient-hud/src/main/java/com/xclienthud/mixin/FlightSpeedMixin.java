package com.xclienthud.mixin;

import com.xclienthud.ModMenuPrefs;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.world.entity.player.Abilities;
import net.minecraft.world.entity.player.Player;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/** Flight Speed: twice as fast creative / spectator flying (only your own player, only in creative or spectator). */
@Mixin(Player.class)
public abstract class FlightSpeedMixin {
   @Inject(method = "getFlyingSpeed", at = @At("RETURN"), cancellable = true)
   private void xclienthud$flightSpeed(CallbackInfoReturnable<Float> cir) {
      if (!ModMenuPrefs.on("flight_speed") || !((Object)this instanceof LocalPlayer player)) {
         return;
      }
      Abilities a = player.getAbilities();
      if (a.flying && (a.instabuild || player.isSpectator())) {
         cir.setReturnValue(cir.getReturnValueF() * 2.0F);
      }
   }
}
