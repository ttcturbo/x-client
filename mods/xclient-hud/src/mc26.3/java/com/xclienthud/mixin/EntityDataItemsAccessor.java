package com.xclienthud.mixin;

import net.minecraft.network.syncher.SynchedEntityData;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.gen.Accessor;

@Mixin(SynchedEntityData.class)
public interface EntityDataItemsAccessor {
   @Accessor("itemsById")
   SynchedEntityData.DataItem<?>[] xclienthud$items();
}
