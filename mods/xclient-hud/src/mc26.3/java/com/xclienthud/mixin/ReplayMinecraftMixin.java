package com.xclienthud.mixin;

import com.xclienthud.replay.Replay;
import net.minecraft.client.Minecraft;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/** Replays: the recorder's clock, and the player's pause and speed. */
@Mixin(Minecraft.class)
public abstract class ReplayMinecraftMixin {
   @Inject(method = "runTick", at = @At("HEAD"))
   private void xclienthud$frame(boolean advance, CallbackInfo ci) {
      Replay.frame((Minecraft)(Object)this);
   }

   @Inject(method = "renderFrame", at = @At("HEAD"))
   private void xclienthud$beforeRender(boolean advance, CallbackInfo ci) {
      Replay.beforeRender((Minecraft)(Object)this);
   }

   @Inject(method = "tick", at = @At("HEAD"))
   private void xclienthud$tickStart(CallbackInfo ci) {
      Replay.tickStart((Minecraft)(Object)this);
   }

   @Inject(method = "tick", at = @At("TAIL"))
   private void xclienthud$tickEnd(CallbackInfo ci) {
      Replay.tickEnd((Minecraft)(Object)this);
   }

   @Inject(method = "getTickTargetMillis", at = @At("RETURN"), cancellable = true)
   private void xclienthud$speed(float normal, CallbackInfoReturnable<Float> cir) {
      if (Replay.watching()) {
         cir.setReturnValue(Replay.tickMillis());
      }
   }

   @Inject(method = "close", at = @At("HEAD"))
   private void xclienthud$close(CallbackInfo ci) {
      Replay.closeGame();
   }
}
