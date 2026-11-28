package com.xclienthud.mixin;

import com.xclienthud.ModMenuPrefs;
import java.time.LocalTime;
import java.time.format.DateTimeFormatter;
import net.minecraft.ChatFormatting;
import net.minecraft.client.gui.components.ChatComponent;
import net.minecraft.network.chat.Component;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.ModifyVariable;

/** Chat Timestamps: every new chat line starts with the time it arrived. */
@Mixin(ChatComponent.class)
public abstract class ChatTimestampMixin {
   @Unique
   private static final DateTimeFormatter XCLIENT_TIME = DateTimeFormatter.ofPattern("HH:mm");

   @ModifyVariable(
      method = "addMessage(Lnet/minecraft/network/chat/Component;Lnet/minecraft/network/chat/MessageSignature;Lnet/minecraft/client/multiplayer/chat/GuiMessageSource;Lnet/minecraft/client/multiplayer/chat/GuiMessageTag;)V",
      at = @At("HEAD"), argsOnly = true, ordinal = 0
   )
   private Component xclienthud$timestamp(Component message) {
      if (!ModMenuPrefs.on("chat_timestamps") || message == null) {
         return message;
      }
      return Component.literal("[" + LocalTime.now().format(XCLIENT_TIME) + "] ").withStyle(ChatFormatting.GRAY).append(message);
   }
}
