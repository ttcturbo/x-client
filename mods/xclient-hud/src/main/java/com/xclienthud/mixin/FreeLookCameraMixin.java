package com.xclienthud.mixin;

import com.xclienthud.ModuleController;
import net.minecraft.client.Camera;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Free Look: while the key is held, the camera uses its own angles instead of the player's. */
@Mixin(Camera.class)
public abstract class FreeLookCameraMixin {
   @Shadow
   protected abstract void setRotation(float yRot, float xRot);

   @Inject(method = "alignWithEntity", at = @At("TAIL"))
   private void xclienthud$freeLook(float partialTick, CallbackInfo ci) {
      if (ModuleController.freeLooking()) {
         this.setRotation(ModuleController.freeLookYaw(), ModuleController.freeLookPitch());
      }
   }
}
