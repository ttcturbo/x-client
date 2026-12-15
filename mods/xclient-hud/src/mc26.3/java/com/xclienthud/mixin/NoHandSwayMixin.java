package com.xclienthud.mixin;

import com.mojang.blaze3d.vertex.PoseStack;
import com.xclienthud.ModMenuPrefs;
import net.minecraft.client.renderer.FirstPersonHandsAndItemsRenderer;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.client.renderer.state.level.FirstPersonHandsAndItemsRenderState;
import net.minecraft.client.renderer.state.level.PlayerRenderState;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * Minecraft 26.3 (hands drawn by FirstPersonHandsAndItemsRenderer). No Hand Sway: your hands stay
 * still when you look around. Vanilla tilts them by (view - lagging bob) * 0.1; making the bob
 * match the view makes that tilt zero.
 */
@Mixin(FirstPersonHandsAndItemsRenderer.class)
public abstract class NoHandSwayMixin {
   @Inject(method = "submitHandsWithItems", at = @At("HEAD"))
   private void xclienthud$noSway(float frameInterp, PoseStack pose, SubmitNodeCollector collector,
         PlayerRenderState player, FirstPersonHandsAndItemsRenderState state, CallbackInfo ci) {
      if (state != null && ModMenuPrefs.on("no_hand_sway")) {
         state.xBob = state.viewXRot;
         state.yBob = state.viewYRot;
      }
   }
}
