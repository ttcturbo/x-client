package com.xclienthud.mixin;

import com.xclienthud.ModMenuPrefs;
import net.minecraft.client.Minecraft;
import net.minecraft.client.renderer.entity.player.AvatarRenderer;
import net.minecraft.world.entity.Avatar;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/** Self Nametag: vanilla never draws a name over the camera entity; show ours in third person (F5). */
@Mixin(AvatarRenderer.class)
public abstract class SelfNametagMixin {
   @Inject(method = "shouldShowName(Lnet/minecraft/world/entity/Avatar;D)Z", at = @At("RETURN"), cancellable = true)
   private void xclienthud$selfNametag(Avatar entity, double distSq, CallbackInfoReturnable<Boolean> cir) {
      if (cir.getReturnValueZ() || !ModMenuPrefs.on("self_nametag")) {
         return;
      }

      Minecraft mc = Minecraft.getInstance();
      if (mc.player != null
         && entity == mc.player
         && mc.getCameraEntity() == entity
         && !mc.options.getCameraType().isFirstPerson()
         && !mc.gui.hud.isHidden()
         && !entity.isInvisible()
         && !entity.isVehicle()) {
         cir.setReturnValue(true);
      }
   }
}
