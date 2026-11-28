package com.xclienthud.mixin;

import com.xclienthud.InfoTracker;
import net.minecraft.client.multiplayer.MultiPlayerGameMode;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.component.PiercingWeapon;
import net.minecraft.world.item.component.SwingAnimation;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** 26.3: piercingAttack also takes the swing animation. */
@Mixin(MultiPlayerGameMode.class)
public abstract class MultiPlayerGameModeMixin {
   @Inject(method = "attack", at = @At("HEAD"))
   private void xclienthud$trackHit(Player player, Entity target, CallbackInfo ci) {
      InfoTracker.onAttack(player, target);
   }

   @Inject(method = "piercingAttack", at = @At("HEAD"))
   private void xclienthud$trackPierce(SwingAnimation swing, PiercingWeapon weapon, CallbackInfo ci) {
      InfoTracker.onPiercingAttack();
   }
}
