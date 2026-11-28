package com.xclienthud.mixin;

import com.xclienthud.ModuleController;
import net.minecraft.client.renderer.LevelRenderer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.ModifyVariable;

/** Block Outline: the box around the block you're looking at uses your color. */
@Mixin(LevelRenderer.class)
public abstract class BlockOutlineMixin {
   @ModifyVariable(method = "submitHitOutline", at = @At("HEAD"), argsOnly = true, ordinal = 0)
   private int xclienthud$outlineColor(int color) {
      return ModuleController.blockOutlineColor(color);
   }
}
