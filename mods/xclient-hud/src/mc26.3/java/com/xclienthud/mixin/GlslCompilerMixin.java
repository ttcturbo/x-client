package com.xclienthud.mixin;

import com.xclienthud.StackPrecommit;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/**
 * Minecraft 26.3 compiles every shader with shaderc (glslang) on Worker-Main threads, and shaderc
 * calls back into Java for #includes in the middle of its deep native recursion. On Windows that
 * lands below the thread's committed stack and kills the game (0xC0000409 in jvm.dll, shaderc.dll
 * on the stack, all 10 of the player's crash dumps). Committing the stack first stops it.
 */
@Mixin(targets = "com.mojang.renderpearl.frontend.shaders.GlslCompiler")
public abstract class GlslCompilerMixin {
   @Inject(method = "compileToSpv", at = @At("HEAD"))
   private void xclienthud$commitStack(CallbackInfoReturnable<?> cir) {
      StackPrecommit.ensure();
   }
}
