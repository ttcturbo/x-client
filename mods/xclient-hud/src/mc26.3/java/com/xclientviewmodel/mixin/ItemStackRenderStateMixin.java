package com.xclientviewmodel.mixin;

import com.mojang.blaze3d.vertex.PoseStack;
import com.xclientviewmodel.XClientViewModel;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.client.renderer.item.ItemStackRenderState;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** The held item's own View Model settings, put on right as the item is drawn (after GreyLine's arm). */
@Mixin(ItemStackRenderState.class)
public abstract class ItemStackRenderStateMixin {
    @Inject(method = "submit", at = @At("HEAD"))
    private void xcvm$itemOnly(PoseStack pose, SubmitNodeCollector collector, int light, int overlay, int outline,
            CallbackInfo ci) {
        XClientViewModel.applyPending(pose);
    }
}
