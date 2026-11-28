package com.xclienthud.mixin;

import com.mojang.blaze3d.vertex.PoseStack;
import com.xclienthud.CrystalTracker;
import com.xclienthud.ModMenuPrefs;
import net.minecraft.client.model.Model;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.client.renderer.entity.EndCrystalRenderer;
import net.minecraft.client.renderer.entity.state.EndCrystalRenderState;
import net.minecraft.client.renderer.feature.ModelFeatureRenderer.CrumblingOverlay;
import net.minecraft.resources.Identifier;
import net.minecraft.world.entity.boss.enderdragon.EndCrystal;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.Redirect;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(EndCrystalRenderer.class)
public abstract class EndCrystalRendererMixin {
   @Inject(method = "extractRenderState", at = @At("TAIL"))
   private void xclienthud$track(EndCrystal entity, EndCrystalRenderState state, float partialTicks, CallbackInfo ci) {
      if (ModMenuPrefs.on("crystal")) {
         CrystalTracker.mark(state.x, state.y, state.z);
         // Spin / bob speed: scale the age the model animates from.
         state.ageInTicks *= ModMenuPrefs.crystalSpin() / 100.0F;
      }
   }

   @Redirect(
      method = "submit",
      at = @At(
         value = "INVOKE",
         target = "Lnet/minecraft/client/renderer/SubmitNodeCollector;submitModel(Lnet/minecraft/client/model/Model;Ljava/lang/Object;Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/resources/Identifier;IIILnet/minecraft/client/renderer/feature/ModelFeatureRenderer$CrumblingOverlay;)V"
      )
   )
   private <S> void xclienthud$tintCage(
      SubmitNodeCollector collector,
      Model<? super S> model,
      S state,
      PoseStack poseStack,
      Identifier texture,
      int lightCoords,
      int overlayCoords,
      int outlineColor,
      CrumblingOverlay crumblingOverlay
   ) {
      boolean on = ModMenuPrefs.on("crystal");
      int tint = on ? ModMenuPrefs.crystalTintArgb() : -1;
      if (on && ModMenuPrefs.opt("crystal_glow", false)) {
         lightCoords = 0xF000F0;
      }
      collector.submitModel(model, state, poseStack, model.renderType(texture), lightCoords, overlayCoords, tint, null, outlineColor, crumblingOverlay);
   }
}
