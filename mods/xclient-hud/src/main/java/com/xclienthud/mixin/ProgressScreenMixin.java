package com.xclienthud.mixin;

import com.xclienthud.BrandingRenderer;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.ProgressScreen;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(ProgressScreen.class)
public abstract class ProgressScreenMixin {
   @Inject(method = "extractRenderState", at = @At("TAIL"))
   private void xclienthud$brand(GuiGraphicsExtractor graphics, int mouseX, int mouseY, float partialTick, CallbackInfo ci) {
      ProgressScreen self = (ProgressScreen)(Object)this;
      BrandingRenderer.drawCornerBrand(graphics, self.getFont(), graphics.guiWidth(), graphics.guiHeight());
   }
}
