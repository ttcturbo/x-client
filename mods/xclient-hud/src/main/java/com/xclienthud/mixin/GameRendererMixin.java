package com.xclienthud.mixin;

import com.mojang.blaze3d.pipeline.RenderTarget;
import com.mojang.blaze3d.resource.CrossFrameResourcePool;
import com.mojang.blaze3d.vertex.PoseStack;
import com.xclienthud.ColorGrade;
import com.xclienthud.ModMenuPrefs;
import com.xclienthud.MotionBlur;
import net.minecraft.client.renderer.state.level.CameraRenderState;
import net.minecraft.client.DeltaTracker;
import net.minecraft.client.renderer.GameRenderer;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.At.Shift;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(GameRenderer.class)
public abstract class GameRendererMixin {
   @Shadow
   @Final
   private RenderTarget mainRenderTarget;
   @Shadow
   @Final
   private CrossFrameResourcePool resourcePool;

   @Inject(method = "render", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/renderer/LevelRenderer;doEntityOutline()V", shift = Shift.AFTER))
   private void xclienthud$motionBlur(DeltaTracker deltaTracker, boolean advanceGameTime, CallbackInfo ci) {
      MotionBlur.apply(this.mainRenderTarget, this.resourcePool);
      // After the blur, so its history frame stays ungraded and the effect never compounds.
      ColorGrade.apply(this.mainRenderTarget, this.resourcePool);
   }

   /** No Hurt Cam: taking damage no longer shakes the camera. */
   @Inject(method = "bobHurt", at = @At("HEAD"), cancellable = true)
   private void xclienthud$noHurtCam(CameraRenderState camera, PoseStack poseStack, CallbackInfo ci) {
      if (ModMenuPrefs.on("no_hurt_cam")) {
         ci.cancel();
      }
   }
}
