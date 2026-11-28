package com.xclienthud.mixin;

import com.xclienthud.ModuleController;
import net.minecraft.client.MouseHandler;
import net.minecraft.client.player.LocalPlayer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Redirect;

/** Zoom slows the mouse while zoomed; Free Look sends the mouse to the camera instead of the player. */
@Mixin(MouseHandler.class)
public abstract class ZoomMouseMixin {
   @Redirect(method = "turnPlayer", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/player/LocalPlayer;turn(DD)V"))
   private void xclienthud$zoomTurn(LocalPlayer player, double yaw, double pitch) {
      double s = ModuleController.zoomSensitivity();
      if (!ModuleController.freeLookTurn(yaw * s, pitch * s)) {
         player.turn(yaw * s, pitch * s);
      }
   }
}
