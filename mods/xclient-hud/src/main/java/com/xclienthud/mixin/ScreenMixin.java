package com.xclienthud.mixin;

import com.xclienthud.MediaView;
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.screens.Screen;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Media Player HUD over any open screen (chat, inventory, menus), with hover tracking for its controls. */
@Mixin(Screen.class)
public abstract class ScreenMixin {
   @Inject(method = "extractRenderStateWithTooltipAndSubtitles", at = @At("TAIL"))
   private void xclienthud$mediaPlayer(GuiGraphicsExtractor graphics, int mouseX, int mouseY, float partialTick, CallbackInfo ci) {
      com.xclienthud.FrameStats.heartbeat();
      MediaView.trackMouse();
      MediaView.draw(graphics);
      com.xclienthud.AutoReconnect.draw(graphics, (Screen)(Object)this);
   }

   @Inject(method = "removed", at = @At("TAIL"))
   private void xclienthud$mediaScreenClosed(CallbackInfo ci) {
      MediaView.screenClosed();
   }
}
