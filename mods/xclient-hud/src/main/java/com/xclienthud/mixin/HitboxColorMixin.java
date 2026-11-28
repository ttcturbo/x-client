package com.xclienthud.mixin;

import com.xclienthud.ModuleController;
import net.minecraft.client.renderer.debug.EntityHitboxDebugRenderer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.ModifyArg;

/** Hitboxes settings: box color, and the look-direction arrow's color (or hidden). */
@Mixin(EntityHitboxDebugRenderer.class)
public abstract class HitboxColorMixin {
   @ModifyArg(method = "showHitboxes", at = @At(value = "INVOKE", target = "Lnet/minecraft/gizmos/GizmoStyle;stroke(I)Lnet/minecraft/gizmos/GizmoStyle;"), index = 0)
   private int xclienthud$boxColor(int color) {
      return ModuleController.hitboxStroke(color);
   }

   @ModifyArg(method = "showHitboxes", at = @At(value = "INVOKE",
      target = "Lnet/minecraft/gizmos/Gizmos;arrow(Lnet/minecraft/world/phys/Vec3;Lnet/minecraft/world/phys/Vec3;I)Lnet/minecraft/gizmos/GizmoProperties;"), index = 2)
   private int xclienthud$arrowColor(int color) {
      return ModuleController.hitboxArrow(color);
   }
}
