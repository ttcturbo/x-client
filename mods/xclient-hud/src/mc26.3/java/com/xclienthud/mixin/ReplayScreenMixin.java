package com.xclienthud.mixin;

import com.xclienthud.replay.Replay;
import net.minecraft.client.gui.Gui;
import net.minecraft.client.gui.screens.Screen;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Replays: Esc opens the replay controls; inventory and chat stay shut. */
@Mixin(value = Gui.class, priority = 900)
public abstract class ReplayScreenMixin {
   @Inject(method = "setScreen", at = @At("HEAD"), cancellable = true)
   private void xclienthud$replayScreen(Screen screen, CallbackInfo ci) {
      if (Replay.blockScreen(screen)) {
         ci.cancel();
      }
   }
}
