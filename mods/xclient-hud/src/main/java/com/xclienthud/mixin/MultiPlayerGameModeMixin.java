package com.xclienthud.mixin;

import com.xclienthud.InfoTracker;
import net.minecraft.client.multiplayer.MultiPlayerGameMode;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.player.Player;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(MultiPlayerGameMode.class)
public abstract class MultiPlayerGameModeMixin {
   @Inject(method = "attack", at = @At("HEAD"))
   private void xclienthud$trackHit(Player player, Entity target, CallbackInfo ci) {
      InfoTracker.onAttack(player, target);
   }

   /** No target arguments taken: 26.3 added a SwingAnimation before the PiercingWeapon, and this needs neither. */
   @Inject(method = "piercingAttack", at = @At("HEAD"))
   private void xclienthud$trackPierce(CallbackInfo ci) {
      InfoTracker.onPiercingAttack();
   }
}
