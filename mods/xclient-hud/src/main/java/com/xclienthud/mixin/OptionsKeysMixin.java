package com.xclienthud.mixin;

import com.xclienthud.ModuleController;
import java.util.Arrays;
import net.minecraft.client.KeyMapping;
import net.minecraft.client.Options;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Mutable;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Puts the module keys (Zoom, Free Look, Snap Look) in Controls, so they can be rebound and are saved. */
@Mixin(Options.class)
public abstract class OptionsKeysMixin {
   @Mutable
   @Shadow
   @Final
   public KeyMapping[] keyMappings;

   @Inject(method = "<init>", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/Options;load()V"))
   private void xclienthud$addModuleKeys(CallbackInfo ci) {
      KeyMapping[] extra = ModuleController.moduleKeys();
      KeyMapping[] all = Arrays.copyOf(this.keyMappings, this.keyMappings.length + extra.length);
      System.arraycopy(extra, 0, all, this.keyMappings.length, extra.length);
      this.keyMappings = all;
   }
}
