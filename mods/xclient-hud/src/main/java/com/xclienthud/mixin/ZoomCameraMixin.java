package com.xclienthud.mixin;

import com.xclienthud.ModuleController;
import net.minecraft.client.Camera;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/** Zoom: narrows the camera's field of view while the zoom key is held. */
@Mixin(Camera.class)
public abstract class ZoomCameraMixin {
   @Inject(method = "getFov", at = @At("RETURN"), cancellable = true)
   private void xclienthud$zoom(CallbackInfoReturnable<Float> cir) {
      cir.setReturnValue(ModuleController.zoomFov(cir.getReturnValueF()));
   }
}
