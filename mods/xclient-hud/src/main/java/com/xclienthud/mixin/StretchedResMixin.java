package com.xclienthud.mixin;

import com.xclienthud.ModuleController;
import net.minecraft.client.Camera;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.ModifyArgs;
import org.spongepowered.asm.mixin.injection.invoke.arg.Args;

/**
 * Stretched Resolution: the world is projected as if the screen were 4:3 (or another ratio) and
 * then fills your widescreen, so everything looks wider, like "4:3 stretched" in competitive games.
 */
@Mixin(Camera.class)
public abstract class StretchedResMixin {
   @ModifyArgs(method = "setupPerspective", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/renderer/Projection;setupPerspective(FFFFF)V"))
   private void xclienthud$stretch(Args args) {
      float ratio = ModuleController.stretchRatio();
      if (ratio > 0.0F) {
         float height = args.get(4);
         args.set(3, height * ratio);
      }
   }
}
