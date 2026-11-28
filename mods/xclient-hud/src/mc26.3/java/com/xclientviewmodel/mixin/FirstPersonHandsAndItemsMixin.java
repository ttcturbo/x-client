package com.xclientviewmodel.mixin;

import com.xclientviewmodel.ViewModelConfig;
import net.minecraft.client.player.FirstPersonHandsAndItems;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.world.item.ItemStack;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.Redirect;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/** Minecraft 26.3: the equip animation and cooldown dip moved from ItemInHandRenderer to here. */
@Mixin(FirstPersonHandsAndItems.class)
public abstract class FirstPersonHandsAndItemsMixin {
    @Shadow private ItemStack mainHandItem;
    @Shadow private ItemStack offHandItem;
    @Shadow private float mainHandHeight;
    @Shadow private float oMainHandHeight;
    @Shadow private float offHandHeight;
    @Shadow private float oOffHandHeight;

    /** 1.8 had no attack-cooldown dip after each hit. */
    @Redirect(method = "tick", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/client/player/LocalPlayer;getItemSwapScale(F)F"))
    private float xcvm$noCooldownDip(LocalPlayer player, float partial) {
        return ViewModelConfig.get().oldAnimations ? 1.0F : player.getItemSwapScale(partial);
    }

    /** Swap the shown item instantly and keep both hands fully raised. */
    @Inject(method = "tick", at = @At("TAIL"))
    private void xcvm$noEquip(LocalPlayer player, CallbackInfo ci) {
        if (player == null || !ViewModelConfig.get().disableEquipAnimation) return;
        mainHandItem = player.getMainHandItem();
        offHandItem = player.getOffhandItem();
        mainHandHeight = oMainHandHeight = 1.0F;
        offHandHeight = oOffHandHeight = 1.0F;
    }
}
