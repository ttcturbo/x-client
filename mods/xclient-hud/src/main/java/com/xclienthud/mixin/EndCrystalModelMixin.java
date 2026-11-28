package com.xclienthud.mixin;

import com.xclienthud.ModMenuPrefs;
import net.minecraft.client.model.geom.ModelPart;
import net.minecraft.client.model.object.crystal.EndCrystalModel;
import net.minecraft.client.renderer.entity.state.EndCrystalRenderState;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(EndCrystalModel.class)
public abstract class EndCrystalModelMixin {
   @Shadow
   public ModelPart innerGlass;
   @Shadow
   public ModelPart cube;
   @Shadow
   public ModelPart base;

   @Inject(method = "setupAnim", at = @At("TAIL"))
   private void xclienthud$cageOnly(EndCrystalRenderState state, CallbackInfo ci) {
      if (!ModMenuPrefs.on("crystal")) {
         // Vanilla never resets these, so put them back after the module was on.
         this.innerGlass.visible = true;
         this.cube.visible = true;
         return;
      }
      // Cage only by default; the core (inner glass + cube) and the bedrock base can be turned back on.
      boolean core = ModMenuPrefs.opt("crystal_core", false);
      this.innerGlass.visible = core;
      this.cube.visible = core;
      this.base.visible = this.base.visible && ModMenuPrefs.opt("crystal_base", false);
   }
}
