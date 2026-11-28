package com.xclienthud.mixin;

import com.xclienthud.PvpOptimizer;
import net.minecraft.client.multiplayer.MultiPlayerGameMode;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.InteractionResult;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.phys.BlockHitResult;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/** Crystal / Anchor Optimizer hooks: run after vanilla has sent the attack or use packet. Same on 26.2 and 26.3. */
@Mixin(MultiPlayerGameMode.class)
public abstract class PvpOptimizerMixin {
   @Inject(method = "attack", at = @At("TAIL"))
   private void xclienthud$crystalOptimizer(Player player, Entity target, CallbackInfo ci) {
      PvpOptimizer.afterAttack(player, target);
   }

   @Inject(method = "useItemOn", at = @At("RETURN"))
   private void xclienthud$anchorOptimizer(LocalPlayer player, InteractionHand hand, BlockHitResult hit, CallbackInfoReturnable<InteractionResult> cir) {
      if (cir.getReturnValue() != null && cir.getReturnValue().consumesAction()) {
         PvpOptimizer.afterUseOn(player, hand, hit);
      }
   }
}
