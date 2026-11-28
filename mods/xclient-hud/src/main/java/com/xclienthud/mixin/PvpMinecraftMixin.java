package com.xclienthud.mixin;

import com.xclienthud.PvpOptimizer;
import net.minecraft.client.Minecraft;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/** Crystal Optimizer re-aiming around attack / use, and the optimizers' tick. Same on 26.2 and 26.3. */
@Mixin(Minecraft.class)
public abstract class PvpMinecraftMixin {
   @Inject(method = "tick", at = @At("HEAD"))
   private void xclienthud$pvpTick(CallbackInfo ci) {
      PvpOptimizer.tick((Minecraft)(Object)this);
   }

   @Inject(method = "startAttack", at = @At("HEAD"))
   private void xclienthud$attackPast(CallbackInfoReturnable<Boolean> cir) {
      PvpOptimizer.attackStarted((Minecraft)(Object)this);
   }

   @Inject(method = "startAttack", at = @At("RETURN"))
   private void xclienthud$attackRestore(CallbackInfoReturnable<Boolean> cir) {
      PvpOptimizer.attackEnded((Minecraft)(Object)this);
   }

   @Inject(method = "startUseItem", at = @At("HEAD"))
   private void xclienthud$usePast(CallbackInfo ci) {
      PvpOptimizer.useStarted((Minecraft)(Object)this);
   }

   @Inject(method = "startUseItem", at = @At("RETURN"))
   private void xclienthud$useRestore(CallbackInfo ci) {
      PvpOptimizer.useEnded((Minecraft)(Object)this);
   }
}
