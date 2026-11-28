package com.xclienthud.mixin;

import com.xclienthud.ModMenuPrefs;
import com.xclienthud.XPauseScreen;
import net.minecraft.client.gui.Gui;
import net.minecraft.client.gui.screens.PauseScreen;
import net.minecraft.client.gui.screens.Screen;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(Gui.class)
public abstract class GuiMixin {
   @Shadow
   public abstract void setScreen(Screen screen);

   /** showsPauseMenu is false for F3+Esc, which pauses without a menu; that stays vanilla. */
   @Inject(method = "setScreen", at = @At("HEAD"), cancellable = true)
   private void xclienthud$escapeMenu(Screen screen, CallbackInfo ci) {
      if (screen instanceof PauseScreen pause && !(screen instanceof XPauseScreen) && pause.showsPauseMenu() && ModMenuPrefs.on("custom_pause")) {
         this.setScreen(new XPauseScreen());
         ci.cancel();
      }
   }
}
