package com.xclienthud.mixin;

import com.xclienthud.ModMenuPrefs;
import net.minecraft.client.renderer.ItemInHandRenderer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.ModifyArg;

/**
 * No Hand Sway: your hands stay still when you look around. Vanilla tilts them by how far the view
 * is ahead of a lagging copy of it (xBob / yBob), so they trail behind when you turn; those are the
 * first two rotations in submitHandsWithItems, and this makes them zero. ModifyArg (not Redirect) so
 * other hand mods can still change the same rotations.
 */
@Mixin(ItemInHandRenderer.class)
public abstract class NoHandSwayMixin {
   @ModifyArg(method = "submitHandsWithItems", index = 0, at = @At(value = "INVOKE",
         target = "Lcom/mojang/math/Axis;rotationDegrees(F)Lorg/joml/Quaternionf;", ordinal = 0))
   private float xclienthud$noPitchSway(float degrees) {
      return ModMenuPrefs.on("no_hand_sway") ? 0.0F : degrees;
   }

   @ModifyArg(method = "submitHandsWithItems", index = 0, at = @At(value = "INVOKE",
         target = "Lcom/mojang/math/Axis;rotationDegrees(F)Lorg/joml/Quaternionf;", ordinal = 1))
   private float xclienthud$noYawSway(float degrees) {
      return ModMenuPrefs.on("no_hand_sway") ? 0.0F : degrees;
   }
}
