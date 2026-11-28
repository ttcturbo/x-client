package com.tungsahur.mixin;

import com.tungsahur.KillEffect;
import net.minecraft.client.renderer.entity.LivingEntityRenderer;
import net.minecraft.client.renderer.entity.state.LivingEntityRenderState;
import net.minecraft.client.renderer.rendertype.RenderType;
import net.minecraft.client.renderer.rendertype.RenderTypes;
import net.minecraft.resources.Identifier;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/** Corpse fade: the kill effect's frozen victim fades out. Everyone else returns straight away (one reference check). */
@Mixin(LivingEntityRenderer.class)
public abstract class LivingEntityRendererMixin {
   @Shadow
   public abstract Identifier getTextureLocation(LivingEntityRenderState state);

   @Inject(method = "getRenderType", at = @At("RETURN"), cancellable = true)
   private void tungsahur$renderType(LivingEntityRenderState state, boolean bodyVisible, boolean translucent, boolean glowing,
      CallbackInfoReturnable<RenderType> cir) {
      if (KillEffect.isCorpse(state) && KillEffect.alphaFor(state) < 0.999F && cir.getReturnValue() != null) {
         cir.setReturnValue(RenderTypes.entityTranslucent(this.getTextureLocation(state)));
      }
   }

   @Inject(method = "getModelTint", at = @At("RETURN"), cancellable = true)
   private void tungsahur$fade(LivingEntityRenderState state, CallbackInfoReturnable<Integer> cir) {
      float a = KillEffect.alphaFor(state);
      if (a < 0.999F) {
         int tint = cir.getReturnValueI();
         int alpha = Math.round((tint >>> 24) * a);
         cir.setReturnValue(alpha << 24 | tint & 0xFFFFFF);
      }
   }

   @Inject(method = "shouldRenderLayers", at = @At("HEAD"), cancellable = true)
   private void tungsahur$layers(LivingEntityRenderState state, CallbackInfoReturnable<Boolean> cir) {
      if (KillEffect.alphaFor(state) < 0.999F) {
         cir.setReturnValue(false);
      }
   }
}
