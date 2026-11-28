package com.xclienthud.mixin;

import java.lang.reflect.Constructor;
import java.lang.reflect.Method;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Pseudo;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/**
 * Animated X Client capes on your own player. Cape Provider's local (owner-only) providers
 * always use the static texture reader, so a cape made of stacked frames showed as one squashed
 * strip. This hands it to Cape Provider's own "sprite" reader instead: a normal 2:1 cape is a
 * single frame there, so static capes look exactly as before. Does nothing without Cape Provider.
 */
@Pseudo
@Mixin(targets = "net.litetex.capes.provider.custom.local.LocalCustomProvider", remap = false)
public abstract class CapeSpriteMixin {
   private static Constructor<?> xclienthud$info;
   private static Method xclienthud$bytes;
   private static Method xclienthud$resolver;

   @Inject(method = "resolveTexture", at = @At("RETURN"), cancellable = true, require = 0)
   private void xclienthud$sprite(CallbackInfoReturnable<Object> cir) {
      Object info = cir.getReturnValue();
      if (info == null) {
         return;
      }

      try {
         if (xclienthud$info == null) {
            Class<?> c = Class.forName("net.litetex.capes.provider.ResolvedTextureInfo$ByteArrayTextureInfo", false, info.getClass().getClassLoader());
            xclienthud$info = c.getConstructor(byte[].class, String.class);
            Class<?> i = Class.forName("net.litetex.capes.provider.ResolvedTextureInfo", false, info.getClass().getClassLoader());
            xclienthud$bytes = i.getMethod("imageBytes");
            xclienthud$resolver = i.getMethod("textureResolverId");
         }

         if (xclienthud$resolver.invoke(info) != null) {
            return;
         }

         byte[] png = (byte[])xclienthud$bytes.invoke(info);
         if (png != null && isSprite(png)) {
            cir.setReturnValue(xclienthud$info.newInstance(png, "sprite"));
         }
      } catch (ReflectiveOperationException | RuntimeException e) {
         // Leave the cape as Cape Provider loaded it.
      }
   }

   /** 2:1 frames stacked top to bottom (more than one frame). */
   private static boolean isSprite(byte[] png) {
      if (png.length < 24 || (png[0] & 0xFF) != 0x89 || png[1] != 'P') {
         return false;
      }
      int w = (png[16] & 0xFF) << 24 | (png[17] & 0xFF) << 16 | (png[18] & 0xFF) << 8 | png[19] & 0xFF;
      int h = (png[20] & 0xFF) << 24 | (png[21] & 0xFF) << 16 | (png[22] & 0xFF) << 8 | png[23] & 0xFF;
      return w >= 64 && h > w / 2 && h % (w / 2) == 0;
   }
}
