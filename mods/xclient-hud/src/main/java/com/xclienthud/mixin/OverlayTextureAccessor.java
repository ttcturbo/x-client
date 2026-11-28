package com.xclienthud.mixin;

import net.minecraft.client.renderer.texture.DynamicTexture;
import net.minecraft.client.renderer.texture.OverlayTexture;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.gen.Accessor;

/** Hit Color repaints the hurt-tint rows of this texture. */
@Mixin(OverlayTexture.class)
public interface OverlayTextureAccessor {
   @Accessor("texture")
   DynamicTexture xclienthud$texture();
}
