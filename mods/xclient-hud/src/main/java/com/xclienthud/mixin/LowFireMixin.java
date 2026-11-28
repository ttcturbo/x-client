package com.xclienthud.mixin;

import com.mojang.blaze3d.vertex.PoseStack;
import com.xclienthud.ModMenuPrefs;
import net.minecraft.client.renderer.ScreenEffectRenderer;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.client.renderer.texture.TextureAtlasSprite;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Low Fire: the on-fire overlay sits lower so it doesn't cover your view. */
@Mixin(ScreenEffectRenderer.class)
public abstract class LowFireMixin {
   @Unique
   private static boolean xclienthud$pushed;

   @Inject(method = "submitFire", at = @At("HEAD"))
   private static void xclienthud$lowFire(PoseStack pose, SubmitNodeCollector collector, TextureAtlasSprite sprite, CallbackInfo ci) {
      xclienthud$pushed = ModMenuPrefs.on("low_fire");
      if (xclienthud$pushed) {
         pose.pushPose();
         pose.translate(0.0F, -0.35F, 0.0F);
      }
   }

   @Inject(method = "submitFire", at = @At("RETURN"))
   private static void xclienthud$lowFireEnd(PoseStack pose, SubmitNodeCollector collector, TextureAtlasSprite sprite, CallbackInfo ci) {
      if (xclienthud$pushed) {
         xclienthud$pushed = false;
         pose.popPose();
      }
   }
}
