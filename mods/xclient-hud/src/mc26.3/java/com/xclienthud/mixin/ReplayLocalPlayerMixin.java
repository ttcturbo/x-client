package com.xclienthud.mixin;

import com.xclienthud.replay.Replay;
import net.minecraft.client.player.LocalPlayer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Replays: the camera moves with the mouse and keys every frame, not with the world's ticks. */
@Mixin(LocalPlayer.class)
public abstract class ReplayLocalPlayerMixin {
   @Inject(method = "tick", at = @At("HEAD"), cancellable = true)
   private void xclienthud$noTick(CallbackInfo ci) {
      if (Replay.watching()) {
         ci.cancel();
      }
   }
}
