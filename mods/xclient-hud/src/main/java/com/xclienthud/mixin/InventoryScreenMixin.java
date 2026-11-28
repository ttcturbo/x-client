package com.xclienthud.mixin;

import com.xclienthud.BrandingRenderer;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.inventory.InventoryScreen;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(InventoryScreen.class)
public abstract class InventoryScreenMixin {
   @Inject(method = "extractRenderState", at = @At("TAIL"))
   private void xclienthud$brandFooter(GuiGraphicsExtractor graphics, int mouseX, int mouseY, float partialTick, CallbackInfo ci) {
      if (!com.xclienthud.ModMenuPrefs.on("inventory_logo")) {
         return;
      }

      InventoryScreen self = (InventoryScreen)(Object)this;
      BrandingRenderer.drawInventoryFooter(graphics, self.getFont(), graphics.guiWidth(), graphics.guiHeight());
   }
}
