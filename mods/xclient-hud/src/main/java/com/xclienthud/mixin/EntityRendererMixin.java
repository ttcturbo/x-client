package com.xclienthud.mixin;

import com.xclienthud.BrandMark;
import com.xclienthud.BrandTracker;
import com.xclienthud.GoldNames;
import net.minecraft.ChatFormatting;
import net.minecraft.client.renderer.entity.EntityRenderer;
import net.minecraft.network.chat.Component;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.player.Player;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

@Mixin(EntityRenderer.class)
public abstract class EntityRendererMixin {
   @Inject(method = "getNameTag", at = @At("RETURN"), cancellable = true)
   private void xclienthud$brandName(Entity entity, CallbackInfoReturnable<Component> cir) {
      Component base = (Component)cir.getReturnValue();
      if (base != null && entity instanceof Player player) {
         GoldNames.tick();
         boolean gold = GoldNames.isGold(player.getUUID(), player.getScoreboardName());
         boolean xc = BrandTracker.isXClient(player.getUUID());
         if (gold || xc) {
            if (gold) {
               base = base.copy().withStyle(ChatFormatting.GOLD);
            }

            if (xc) {
               base = BrandMark.prefix(base);
            }

            cir.setReturnValue(base);
         }
      }
   }
}
