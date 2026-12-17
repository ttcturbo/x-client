package com.xclienthud.mixin;

import com.mojang.blaze3d.vertex.PoseStack;
import com.xclienthud.TotemPop;
import net.minecraft.client.renderer.ScreenEffectRenderer;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.client.renderer.state.level.PlayerRenderState;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(ScreenEffectRenderer.class)
public abstract class TotemDrawMixin {
   @Inject(method = "renderItemActivationAnimation", at = @At("HEAD"))
   private void xclienthud$popDrawn(PlayerRenderState player, PoseStack pose, float partial, SubmitNodeCollector collector, CallbackInfo ci) {
      if (player.itemActivation != null) {
         TotemPop.drew(player.itemActivation.itemState.isEmpty(), player.itemActivation.itemState.getModelBoundingBox());
      }
   }
}
