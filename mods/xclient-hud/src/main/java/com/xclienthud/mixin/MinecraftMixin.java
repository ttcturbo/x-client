package com.xclienthud.mixin;

import com.xclienthud.BrandTracker;
import com.xclienthud.DeathWaypointTracker;
import com.xclienthud.GoldNames;
import com.xclienthud.HudEditController;
import com.xclienthud.InfoTracker;
import com.xclienthud.ModMenuController;
import com.xclienthud.RecordingBridge;
import com.xclienthud.SkinRefresh;
import com.xclienthud.TotemReload;
import com.xclienthud.WaypointController;
import net.minecraft.client.Minecraft;
import com.xclienthud.MediaView;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(Minecraft.class)
public abstract class MinecraftMixin {
   @Inject(method = "tick", at = @At("HEAD"))
   private void xclienthud$menuHotkey(CallbackInfo ci) {
      ModMenuController.pollHotkey((Minecraft)(Object)this);
   }

   @Inject(method = "tick", at = @At("TAIL"))
   private void xclienthud$tickEdit(CallbackInfo ci) {
      Minecraft mc = (Minecraft)(Object)this;
      ModMenuController.tick(mc);
      HudEditController.tick(mc);
      WaypointController.tick(mc);
      com.xclienthud.ModuleController.tick(mc);
      DeathWaypointTracker.tick(mc);
      RecordingBridge.tick();
      com.xclienthud.PingTracker.tick(mc);
      GoldNames.tick();
      BrandTracker.tick(mc);
      SkinRefresh.tick(mc);
      TotemReload.tick(mc);
      InfoTracker.tick(mc);
      MediaView.tick(mc);
   }
}
