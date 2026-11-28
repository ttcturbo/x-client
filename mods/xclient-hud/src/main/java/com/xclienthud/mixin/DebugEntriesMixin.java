package com.xclienthud.mixin;

import com.xclienthud.ModMenuPrefs;
import net.minecraft.client.gui.components.debug.DebugScreenEntries;
import net.minecraft.client.gui.components.debug.DebugScreenEntryList;
import net.minecraft.resources.Identifier;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/**
 * Chunk Borders: the module turns vanilla's chunk borders on while it is on.
 * Hitboxes are left to vanilla: F3+B shows and hides them fully; the Hitboxes module only
 * colors them (see HitboxColorMixin), and turning the module on also shows them.
 * Nothing is written to debug-profile.json for these.
 */
@Mixin(DebugScreenEntryList.class)
public abstract class DebugEntriesMixin {
   @Inject(method = "isCurrentlyEnabled", at = @At("HEAD"), cancellable = true)
   private void xclienthud$moduleEntries(Identifier id, CallbackInfoReturnable<Boolean> cir) {
      if (DebugScreenEntries.CHUNK_BORDERS.equals(id) && ModMenuPrefs.on("chunk_borders")) {
         cir.setReturnValue(true);
      }
   }
}
