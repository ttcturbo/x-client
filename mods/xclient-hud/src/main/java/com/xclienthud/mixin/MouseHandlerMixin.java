package com.xclienthud.mixin;

import com.mojang.blaze3d.platform.InputConstants;
import com.xclienthud.KeystrokesTracker;
import com.xclienthud.MediaView;
import net.minecraft.client.Minecraft;
import net.minecraft.client.MouseHandler;
import net.minecraft.client.input.MouseButtonInfo;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(MouseHandler.class)
public abstract class MouseHandlerMixin {
   /** Counts every real mouse press for CPS, polling once per tick misses fast clicks. */
   @Inject(method = "onButton", at = @At("HEAD"))
   private void xclienthud$countClick(long window, MouseButtonInfo info, int action, CallbackInfo ci) {
      if (action == InputConstants.PRESS) {
         KeystrokesTracker.onMousePress(info.button());
      }
   }

   /** With a screen open, clicks on the Media Player HUD go to the player and never reach the screen. */
   @Inject(method = "onButton", at = @At("HEAD"), cancellable = true)
   private void xclienthud$mediaClick(long window, MouseButtonInfo info, int action, CallbackInfo ci) {
      if (Minecraft.getInstance().gui.screen() == null) {
         return;
      }
      if (action == InputConstants.PRESS ? MediaView.mouseDown(info.button()) : action == InputConstants.RELEASE && MediaView.mouseUp(info.button())) {
         ci.cancel();
      }
   }

   @Inject(method = "onScroll", at = @At("HEAD"), cancellable = true)
   private void xclienthud$mediaScroll(long window, double horizontal, double vertical, CallbackInfo ci) {
      if (Minecraft.getInstance().gui.screen() != null && MediaView.scroll(vertical)) {
         ci.cancel();
      }
   }
}
