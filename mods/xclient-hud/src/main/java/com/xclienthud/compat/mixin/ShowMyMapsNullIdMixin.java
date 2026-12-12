package com.xclienthud.compat.mixin;

import net.minecraft.world.level.saveddata.maps.MapId;
import net.minecraft.world.level.saveddata.maps.MapItemSavedData;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/**
 * Show My Maps 1.3.0 crash fix. Drawing a map in an inventory slot looks its id up in a
 * ConcurrentHashMap set, and a map item with no id (a blank or broken map) passed null, which
 * that set rejects with a NullPointerException: the game crashed while "Rendering screen".
 * A map with no id has no picture to show, so answer "no data" for it.
 */
@Mixin(targets = "org.dx.show_my_maps.client.MapDataAccess", remap = false)
public abstract class ShowMyMapsNullIdMixin {
    @Inject(method = "find", at = @At("HEAD"), cancellable = true, require = 0)
    private static void xclienthud$noIdNoMap(MapId id, CallbackInfoReturnable<MapItemSavedData> cir) {
        if (id == null) cir.setReturnValue(null);
    }
}
