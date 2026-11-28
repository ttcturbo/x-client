package com.tungsahur.mixin;

import com.mojang.blaze3d.vertex.PoseStack;
import com.tungsahur.KillEffect;
import net.minecraft.client.renderer.LevelRenderer;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.client.renderer.entity.EntityRenderDispatcher;
import net.minecraft.client.renderer.state.CameraRenderState;
import net.minecraft.client.renderer.state.LevelRenderState;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** The kill effect draws in the entity pass (1.21.11 copy: render states live in net.minecraft.client.renderer.state). */
@Mixin(LevelRenderer.class)
public abstract class LevelRendererMixin {
   @Shadow
   @Final
   private EntityRenderDispatcher entityRenderDispatcher;

   @Inject(method = "submitEntities", at = @At("HEAD"))
   private void tungsahur$hideVictim(PoseStack poseStack, LevelRenderState state, SubmitNodeCollector collector, CallbackInfo ci) {
      KillEffect.hideVictim(state.entityRenderStates);
   }

   @Inject(method = "submitEntities", at = @At("TAIL"))
   private void tungsahur$killEffect(PoseStack poseStack, LevelRenderState state, SubmitNodeCollector collector, CallbackInfo ci) {
      if (!KillEffect.running()) {
         return;
      }

      CameraRenderState camera = state.cameraRenderState;
      EntityRenderDispatcher dispatcher = this.entityRenderDispatcher;
      KillEffect.submit(poseStack, camera.pos, camera.orientation, collector, dispatcher,
         (s, x, y, z, pose) -> dispatcher.submit(s, camera, x, y, z, pose, collector));
   }
}
