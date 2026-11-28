package com.xclienthud.mixin;

import com.xclienthud.ChatKeySounds;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.components.EditBox;
import net.minecraft.client.gui.screens.ChatScreen;
import net.minecraft.client.input.CharacterEvent;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

@Mixin(EditBox.class)
public abstract class EditBoxMixin {
   @Inject(method = "charTyped", at = @At("RETURN"))
   private void xclienthud$chatTap(CharacterEvent event, CallbackInfoReturnable<Boolean> cir) {
      if (Boolean.TRUE.equals(cir.getReturnValue())) {
         Minecraft mc = Minecraft.getInstance();
         if (mc != null && mc.gui != null && mc.gui.screen() instanceof ChatScreen) {
            ChatKeySounds.tap(false);
         }
      }
   }
}
