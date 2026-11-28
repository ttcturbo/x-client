package com.xclienthud.mixin;

import com.xclienthud.ModMenuPrefs;
import net.minecraft.client.Minecraft;
import net.minecraft.client.player.LocalPlayer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(LocalPlayer.class)
public abstract class LocalPlayerMixin {
   @Unique
   private static boolean xclienthud$sprintToggled;
   @Unique
   private static boolean xclienthud$sprintKeyWasDown;

   @Inject(method = "aiStep", at = @At("TAIL"))
   private void xclienthud$toggleSprint(CallbackInfo ci) {
      LocalPlayer self = (LocalPlayer)(Object)this;
      Minecraft mc = Minecraft.getInstance();
      if (mc != null && mc.player == self && mc.options != null) {
         if (!ModMenuPrefs.on("toggle_sprint")) {
            xclienthud$sprintToggled = false;
            xclienthud$sprintKeyWasDown = false;
         } else {
            boolean sprintKey = mc.options.keySprint.isDown();
            if (sprintKey && !xclienthud$sprintKeyWasDown) {
               xclienthud$sprintToggled = !xclienthud$sprintToggled;
            }

            xclienthud$sprintKeyWasDown = sprintKey;
            if (xclienthud$sprintToggled && self.input != null && self.input.hasForwardImpulse()) {
               self.setSprinting(true);
            }
         }
      }
   }
}
