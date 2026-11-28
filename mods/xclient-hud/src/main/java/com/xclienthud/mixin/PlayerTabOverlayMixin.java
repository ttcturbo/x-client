package com.xclienthud.mixin;

import com.xclienthud.BrandMark;
import com.xclienthud.BrandTracker;
import com.xclienthud.GoldNames;
import java.util.UUID;
import net.minecraft.ChatFormatting;
import net.minecraft.client.gui.components.PlayerTabOverlay;
import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.network.chat.Component;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

@Mixin(PlayerTabOverlay.class)
public abstract class PlayerTabOverlayMixin {
   @Inject(method = "getNameForDisplay", at = @At("RETURN"), cancellable = true)
   private void xclienthud$brandName(PlayerInfo info, CallbackInfoReturnable<Component> cir) {
      GoldNames.tick();
      Component base = (Component)cir.getReturnValue();
      if (base != null) {
         UUID id = info.getProfile().id();
         String name = info.getProfile().name();
         boolean gold = GoldNames.isGold(id, name);
         boolean xc = BrandTracker.isXClient(id);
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
