package com.xclienthud.mixin;

import com.xclienthud.replay.Replay;
import net.minecraft.client.player.RemotePlayer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Replays: puts the recorded player exactly where they were each tick, instead of easing toward it. */
@Mixin(RemotePlayer.class)
public abstract class ReplayRemotePlayerMixin {
   @Inject(method = "aiStep", at = @At("HEAD"))
   private void xclienthud$place(CallbackInfo ci) {
      Replay.placeSelf((RemotePlayer)(Object)this);
   }
}
