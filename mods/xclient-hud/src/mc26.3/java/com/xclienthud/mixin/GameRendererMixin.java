package com.xclienthud.mixin;

import com.mojang.blaze3d.pipeline.RenderTarget;
import com.mojang.blaze3d.resource.CrossFrameResourcePool;
import com.mojang.blaze3d.vertex.PoseStack;
import com.xclienthud.ColorGrade;
import com.xclienthud.ModMenuPrefs;
import com.xclienthud.MotionBlur;
import net.minecraft.client.renderer.GameRenderer;
import net.minecraft.client.renderer.state.level.CameraRenderState;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.At.Shift;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Minecraft 26.3: render() lost its arguments and the outline pass is blitEntityOutline. */
@Mixin(GameRenderer.class)
public abstract class GameRendererMixin {
   @Shadow
   @Final
   private RenderTarget mainRenderTarget;
   @Shadow
   @Final
   private CrossFrameResourcePool resourcePool;

   @Inject(method = "render()V", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/renderer/LevelRenderer;blitEntityOutline()V", shift = Shift.AFTER))
   private void xclienthud$motionBlur(CallbackInfo ci) {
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
