package com.xclienthud.mixin;

import com.xclienthud.ChatKeySounds;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.components.AbstractWidget;
import net.minecraft.client.gui.screens.PauseScreen;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.sounds.SoundManager;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(AbstractWidget.class)
public abstract class AbstractWidgetMixin {
   @Inject(method = "playButtonClickSound", at = @At("HEAD"), cancellable = true)
   private static void xclienthud$creamyClick(SoundManager soundManager, CallbackInfo ci) {
      Minecraft mc = Minecraft.getInstance();
      if (mc != null && mc.gui != null) {
         Screen screen = mc.gui.screen();
         if (screen != null && isSettingsUi(screen)) {
            ChatKeySounds.uiClick();
            ci.cancel();
         }
      }
   }

   private static boolean isSettingsUi(Screen screen) {
      if (screen instanceof PauseScreen) {
         return true;
      }

      String name = screen.getClass().getName();
      return name.contains(".options.")
         || name.contains("OptionsScreen")
         || name.contains("VideoSettings")
         || name.contains("SoundOptions")
         || name.contains("Controls")
         || name.contains("MouseSettings")
         || name.contains("LanguageSelect")
         || name.contains("ChatOptions")
         || name.contains("SkinCustomization")
         || name.contains("Accessibility")
         || name.contains("OnlineOptions")
         || name.contains("PackSelection");
   }
}
