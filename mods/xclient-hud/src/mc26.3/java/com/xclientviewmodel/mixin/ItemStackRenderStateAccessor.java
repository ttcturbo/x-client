package com.xclientviewmodel.mixin;

import net.minecraft.client.renderer.item.ItemStackRenderState;
import net.minecraft.world.item.ItemDisplayContext;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.gen.Accessor;

/** Lets the hand mixin find where a held item sits, to put the fist on its grip. */
@Mixin(ItemStackRenderState.class)
public interface ItemStackRenderStateAccessor {
    @Accessor("layers")
    ItemStackRenderState.LayerRenderState[] xcvm$layers();

    @Accessor("activeLayerCount")
    int xcvm$layerCount();

    @Accessor("displayContext")
    ItemDisplayContext xcvm$context();
}
