package com.xclientviewmodel.mixin;

import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.math.Axis;
import com.xclientviewmodel.ViewModelConfig;
import com.xclientviewmodel.XClientViewModel;
import net.fabricmc.loader.api.FabricLoader;
import net.minecraft.client.Minecraft;
import net.minecraft.client.player.AbstractClientPlayer;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.client.renderer.ItemInHandRenderer;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.tags.ItemTags;
import net.minecraft.util.Mth;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.entity.HumanoidArm;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.BlockItem;
import net.minecraft.world.item.CrossbowItem;
import net.minecraft.world.item.ItemUseAnimation;
import net.minecraft.world.item.Items;
import net.minecraft.world.item.ItemStack;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.Redirect;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

@Mixin(ItemInHandRenderer.class)
public abstract class ItemInHandRendererMixin {
    @Shadow @Final private Minecraft minecraft;
    @Shadow private ItemStack mainHandItem;
    @Shadow private ItemStack offHandItem;
    @Shadow private float mainHandHeight;
    @Shadow private float oMainHandHeight;
    @Shadow private float offHandHeight;
    @Shadow private float oOffHandHeight;

    @Shadow
    private void submitArmWithItem(AbstractClientPlayer player, float frameInterp, float xRot, InteractionHand hand,
            float attack, ItemStack stack, float inverseArmHeight, PoseStack pose, SubmitNodeCollector collector,
            int light) {
        throw new AssertionError();
    }

    @Shadow
    private void swingArm(float attack, PoseStack pose, int side, HumanoidArm arm) {
        throw new AssertionError();
    }

    /** Set while we re-run submitArmWithItem with our own swing / height values. */
    @Unique private boolean xcvm$reentry;
    /** Swing progress of the hand being drawn, after our offsets. */
    @Unique private float xcvm$attack;
    /** Swing progress vanilla passed in, before our offsets. */
    @Unique private float xcvm$rawAttack;
    /** Set between applyEatTransform and the arm transform that follows it. */
    @Unique private HumanoidArm xcvm$eatingArm;

    @Shadow
    private void applyItemArmAttackTransform(PoseStack pose, HumanoidArm arm, float attack) {
        throw new AssertionError();
    }

    @Inject(method = "submitArmWithItem", at = @At("HEAD"), cancellable = true)
    private void xcvm$head(AbstractClientPlayer player, float frameInterp, float xRot, InteractionHand hand,
            float attack, ItemStack stack, float inverseArmHeight, PoseStack pose, SubmitNodeCollector collector,
            int light, CallbackInfo ci) {
        if (xcvm$reentry) return;
        xcvm$eatingArm = null;
        ViewModelConfig cfg = ViewModelConfig.get();
        if (cfg.hideHands) {
            ci.cancel();
            return;
        }
        float a = cfg.disableSwing ? 0 : attack;
        // The offset is the resting point; a real swing runs from there to the end.
        float rest = Mth.clamp(hand == InteractionHand.MAIN_HAND ? cfg.mainSwingOffset : cfg.offSwingOffset, 0, 1);
        if (rest > 0) a = rest + a * (1 - rest);
        xcvm$attack = a;
        xcvm$rawAttack = attack;
        if (a == attack) return;
        xcvm$reentry = true;
        try {
            submitArmWithItem(player, frameInterp, xRot, hand, a, stack, inverseArmHeight, pose, collector, light);
        } finally {
            xcvm$reentry = false;
        }
        ci.cancel();
    }

    /** Position moves the whole hand in screen space, before vanilla places it. */
    @Inject(method = "submitArmWithItem", at = @At(value = "INVOKE",
            target = "Lcom/mojang/blaze3d/vertex/PoseStack;pushPose()V", shift = At.Shift.AFTER, ordinal = 0))
    private void xcvm$position(AbstractClientPlayer player, float frameInterp, float xRot, InteractionHand hand,
            float attack, ItemStack stack, float inverseArmHeight, PoseStack pose, SubmitNodeCollector collector,
            int light, CallbackInfo ci) {
        // the settings are for held items: an empty hand stays where vanilla puts it
        if (stack.isEmpty() || xcvm$vanillaPose(player, hand, stack)) return;
        ViewModelConfig.Hand h = ViewModelConfig.get().hand(hand == InteractionHand.MAIN_HAND);
        float w = xcvm$strength(hand);
        if (w > 0 && (h.x != 0 || h.y != 0 || h.z != 0)) pose.translate(w * h.x * xcvm$side(player, hand), w * h.y, w * h.z);
    }

    /** How much of this hand's settings to apply: another mod may fade the main hand out for its own animation. */
    @Unique
    private static float xcvm$strength(InteractionHand hand) {
        if (hand != InteractionHand.MAIN_HAND) return 1.0F;
        return Mth.clamp((float) XClientViewModel.mainHandStrength.getAsDouble(), 0.0F, 1.0F);
    }

    /**
     * Drawing a bow, charging a crossbow or trident, eating, blocking and the like, or aiming a loaded crossbow:
     * vanilla's own pose, untouched, since the settings would throw it off.
     */
    @Unique
    private static boolean xcvm$vanillaPose(AbstractClientPlayer player, InteractionHand hand, ItemStack stack) {
        if (stack.is(Items.CROSSBOW) && CrossbowItem.isCharged(stack)) return true;
        return player.isUsingItem() && player.getUsedItemHand() == hand && player.getUseItemRemainingTicks() > 0
                && stack.getUseAnimation() != ItemUseAnimation.NONE;
    }

    /** Items vanilla already holds at their own angle: the rotation settings would turn them sideways. */
    @Unique
    private static boolean xcvm$ownAngle(ItemStack stack) {
        return stack.is(Items.CROSSBOW) || stack.is(Items.TRIDENT) || stack.is(Items.SHIELD);
    }

    /** Rotation and scale turn the item about its own grip, right before it is drawn. */
    @Inject(method = "submitArmWithItem", at = {
            @At(value = "INVOKE", target = "Lnet/minecraft/client/renderer/ItemInHandRenderer;renderItem(Lnet/minecraft/world/entity/LivingEntity;Lnet/minecraft/world/item/ItemStack;Lnet/minecraft/world/item/ItemDisplayContext;Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/SubmitNodeCollector;I)V"),
            @At(value = "INVOKE", target = "Lnet/minecraft/client/renderer/ItemInHandRenderer;renderPlayerArm(Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/SubmitNodeCollector;IFFLnet/minecraft/world/entity/HumanoidArm;)V")
    })
    private void xcvm$rotateScale(AbstractClientPlayer player, float frameInterp, float xRot, InteractionHand hand,
            float attack, ItemStack stack, float inverseArmHeight, PoseStack pose, SubmitNodeCollector collector,
            int light, CallbackInfo ci) {
        if (stack.isEmpty() || xcvm$vanillaPose(player, hand, stack)) return;
        ViewModelConfig cfg = ViewModelConfig.get();
        ViewModelConfig.Hand h = cfg.hand(hand == InteractionHand.MAIN_HAND);
        int side = xcvm$side(player, hand);
        float w = xcvm$strength(hand);
        if (w <= 0) return;
        if (cfg.idleSwordPose && xcvm$rawAttack == 0 && !player.isUsingItem() && stack.is(ItemTags.SWORDS)) {
            XClientViewModel.rot(pose, Axis.YP.rotationDegrees(w * side * -20));
            XClientViewModel.rot(pose, Axis.ZP.rotationDegrees(w * side * 25));
            XClientViewModel.rot(pose, Axis.XP.rotationDegrees(w * -15));
        }
        xcvm$turn(pose, h, side, w);
    }

    /** The hand's rotation and scale settings, at strength w. */
    @Unique
    private static void xcvm$turn(PoseStack pose, ViewModelConfig.Hand h, int side, float w) {
        if (h.pitch != 0) XClientViewModel.rot(pose, Axis.XP.rotationDegrees(w * h.pitch));
        if (h.yaw != 0) XClientViewModel.rot(pose, Axis.YP.rotationDegrees(w * h.yaw * side));
        if (h.roll != 0) XClientViewModel.rot(pose, Axis.ZP.rotationDegrees(w * h.roll * side));
        if (h.scale != 1.0F) {
            float s = 1.0F + (h.scale - 1.0F) * w;
            pose.scale(s, s, s);
        }
    }

    @Shadow
    private void applyItemArmTransform(PoseStack pose, HumanoidArm arm, float inverseArmHeight) {
        throw new AssertionError();
    }

    /**
     * Show Hands: the empty main hand sits where it would holding an item, with the same position, rotation and size
     * settings and the same fist, just with nothing in it. Without Show Hands it stays vanilla's bare arm.
     */
    @Redirect(method = "submitArmWithItem", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/renderer/ItemInHandRenderer;renderPlayerArm(Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/SubmitNodeCollector;IFFLnet/minecraft/world/entity/HumanoidArm;)V"))
    private void xcvm$emptyHand(ItemInHandRenderer self, PoseStack pose, SubmitNodeCollector collector, int light,
            float inverseArmHeight, float attack, HumanoidArm arm) {
        if (!ViewModelConfig.get().showHands) {
            renderPlayerArm(pose, collector, light, inverseArmHeight, attack, arm);
            return;
        }
        int side = arm == HumanoidArm.RIGHT ? 1 : -1;
        // vanilla only draws an empty hand for the main hand
        ViewModelConfig.Hand h = ViewModelConfig.get().hand(true);
        float w = xcvm$strength(InteractionHand.MAIN_HAND);
        pose.translate(w * h.x * side, w * h.y, w * h.z);
        // the same placement and swing vanilla gives a held item (the whack swing)
        applyItemArmTransform(pose, arm, inverseArmHeight);
        swingArm(attack, pose, side, arm);
        xcvm$turn(pose, h, side, w);
        // the fist where it would close on a held item, the arm pointing straight back to your body
        pose.translate(side * 0.22F, -0.18F, 0.12F);
        pose.translate(-side * 0.72F, 0.489F, 1.025F);
        renderPlayerArm(pose, collector, light, 0.0F, 0.0F, arm);
    }

    /** GreyLine draws the hands itself (with per-item grips) and follows our Show Hands toggle. */
    @Unique private static final boolean XCVM$GREYLINE = FabricLoader.getInstance().isModLoaded("greyline");

    /**
     * Show Hands: draw the arm holding the item. It rides the item's own transform, so it swings with it and the
     * position, rotation and scale settings move it too.
     */
    @Inject(method = "submitArmWithItem", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/renderer/ItemInHandRenderer;renderItem(Lnet/minecraft/world/entity/LivingEntity;Lnet/minecraft/world/item/ItemStack;Lnet/minecraft/world/item/ItemDisplayContext;Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/SubmitNodeCollector;I)V"))
    private void xcvm$showHand(AbstractClientPlayer player, float frameInterp, float xRot, InteractionHand hand,
            float attack, ItemStack stack, float inverseArmHeight, PoseStack pose, SubmitNodeCollector collector,
            int light, CallbackInfo ci) {
        if (stack.isEmpty() || xcvm$vanillaPose(player, hand, stack)) return;
        int side = xcvm$side(player, hand);
        boolean ownAngle = xcvm$ownAngle(stack);
        boolean bow = stack.is(Items.BOW);
        // a totem is held round its middle, so it sits in the centre of the fist
        boolean totem = stack.is(Items.TOTEM_OF_UNDYING);
        if (!XCVM$GREYLINE && ViewModelConfig.get().showHands && !player.isInvisible()) {
            boolean block = stack.getItem() instanceof BlockItem;
            pose.pushPose();
            // the fist sits right under the item, so it sticks up out of the top of the fist, or round the middle of
            // a bow or an item vanilla holds at its own angle
            if (ownAngle || bow || totem) pose.translate(side * 0.07F, 0.2F, 0.07F);
            else if (block) pose.translate(0.0F, -0.16F, 0.08F);
            else pose.translate(side * 0.22F, -0.18F, 0.12F);
            // the arm points straight forward from your body to the fist, untilted
            // renderPlayerArm draws the fist at about (0.72, -0.489, -1.025)
            pose.translate(-side * 0.72F, 0.489F, 1.025F);
            renderPlayerArm(pose, collector, light, 0.0F, 0.0F, side == 1 ? HumanoidArm.RIGHT : HumanoidArm.LEFT);
            pose.popPose();
        }
        // the item on its own: moved, turned and sized about the fist, while the fist stays put
        // (only this item's own settings; GreyLine draws its arm after this, so those wait until the item is drawn)
        ViewModelConfig.ItemAdjust ia = ViewModelConfig.get().hand(hand == InteractionHand.MAIN_HAND).item(stack);
        float iw = xcvm$strength(hand);
        XClientViewModel.dropPending();
        if (iw > 0 && ia != null) {
            boolean blk = stack.getItem() instanceof BlockItem;
            float fx = (ownAngle || bow || totem) ? side * 0.07F : blk ? 0.0F : side * 0.22F;
            float fy = (ownAngle || bow || totem) ? 0.2F : -0.16F - (blk ? 0.0F : 0.02F);
            float fz = (ownAngle || bow || totem) ? 0.07F : blk ? 0.08F : 0.12F;
            if (XCVM$GREYLINE) {
                PoseStack local = new PoseStack();
                XClientViewModel.itemAdjust(local, ia, side, iw, fx, fy, fz);
                XClientViewModel.deferItem(pose, local);
            } else {
                XClientViewModel.itemAdjust(pose, ia, side, iw, fx, fy, fz);
            }
        }
        if (ownAngle || bow) {
            // the crossbow, trident or shield goes back to vanilla's angle round the fist; the bow, drawn corner to
            // corner on its picture, stands up straight in it and the crossbow tips up to point ahead
            pose.translate(side * 0.07F, 0.2F, 0.07F);
            if (ownAngle) XClientViewModel.unturn(pose, hand == InteractionHand.MAIN_HAND, side);
            if (bow) XClientViewModel.rot(pose, Axis.XP.rotationDegrees(-70.0F));
            if (stack.is(Items.CROSSBOW)) XClientViewModel.rot(pose, Axis.ZP.rotationDegrees(side * -45.0F));
            pose.translate(-side * 0.07F, -0.2F, -0.07F);
        }
    }

    /** Right as the held item is drawn (after GreyLine's arm): that item's own settings. */
    @Inject(method = "renderItem", at = @At("HEAD"))
    private void xcvm$itemOnly(net.minecraft.world.entity.LivingEntity entity, ItemStack stack,
            net.minecraft.world.item.ItemDisplayContext context, PoseStack pose, SubmitNodeCollector collector, int light,
            CallbackInfo ci) {
        XClientViewModel.applyPending(pose);
    }

    /** An item-only setting that never reached its item must not land on something else. */
    @Inject(method = "submitArmWithItem", at = @At("TAIL"))
    private void xcvm$dropPending(AbstractClientPlayer player, float frameInterp, float xRot, InteractionHand hand,
            float attack, ItemStack stack, float inverseArmHeight, PoseStack pose, SubmitNodeCollector collector,
            int light, CallbackInfo ci) {
        XClientViewModel.dropPending();
    }

    @Shadow
    private void renderPlayerArm(PoseStack pose, SubmitNodeCollector collector, int light, float inverseArmHeight,
            float attack, HumanoidArm arm) {
        throw new AssertionError();
    }

    @Unique
    private static int xcvm$side(AbstractClientPlayer player, InteractionHand hand) {
        HumanoidArm arm = hand == InteractionHand.MAIN_HAND ? player.getMainArm() : player.getMainArm().getOpposite();
        return arm == HumanoidArm.RIGHT ? 1 : -1;
    }

    @Inject(method = "applyEatTransform", at = @At("HEAD"), cancellable = true)
    private void xcvm$eat(PoseStack pose, float frameInterp, HumanoidArm arm, ItemStack stack, Player player,
            CallbackInfo ci) {
        ViewModelConfig cfg = ViewModelConfig.get();
        if (!cfg.customEatAnimation && !cfg.disableVanillaEat) return;
        ci.cancel();
        if (!cfg.customEatAnimation) return;
        int side = arm == HumanoidArm.RIGHT ? 1 : -1;
        float remaining = player.getUseItemRemainingTicks() - frameInterp + 1.0F;
        float progress = remaining / stack.getUseDuration(player);
        if (progress < 0.8F) {
            float t = remaining / 4.0F * (float) Math.PI;
            float jiggleY = Mth.abs(Mth.cos(t) * 0.1F) * cfg.eatIntensityY;
            float jiggleX = Mth.sin(t) * 0.05F * cfg.eatIntensityX * side;
            pose.translate(jiggleX, jiggleY, 0.0F);
        }
        if (cfg.disableVanillaEat) return;
        // Vanilla's raise-to-mouth, kept so only the jiggle changes.
        float lift = 1.0F - (float) Math.pow(progress, 27.0);
        pose.translate(lift * 0.6F * side, lift * -0.5F, 0.0F);
        XClientViewModel.rot(pose, Axis.YP.rotationDegrees(side * lift * 90.0F));
        XClientViewModel.rot(pose, Axis.XP.rotationDegrees(lift * 10.0F));
        XClientViewModel.rot(pose, Axis.ZP.rotationDegrees(side * lift * 30.0F));
    }

    /** 1.8 let you swing while eating or drinking. */
    @Inject(method = "applyEatTransform", at = @At("TAIL"))
    private void xcvm$eatSwing(PoseStack pose, float frameInterp, HumanoidArm arm, ItemStack stack, Player player,
            CallbackInfo ci) {
        if (ViewModelConfig.get().oldAnimations && xcvm$attack > 0) {
            swingArm(xcvm$attack, pose, arm == HumanoidArm.RIGHT ? 1 : -1, arm);
            xcvm$eatingArm = arm;
        }
    }

    /** Second half of the 1.8 eat swing: the swing rotation, after vanilla raises the arm. */
    @Inject(method = "applyItemArmTransform", at = @At("TAIL"))
    private void xcvm$eatSwingTurn(PoseStack pose, HumanoidArm arm, float inverseArmHeight, CallbackInfo ci) {
        if (xcvm$eatingArm != arm) return;
        xcvm$eatingArm = null;
        applyItemArmAttackTransform(pose, arm, xcvm$attack);
    }

    @Inject(method = "applyItemArmAttackTransform", at = @At("HEAD"), cancellable = true)
    private void xcvm$swingMode(PoseStack pose, HumanoidArm arm, float attack, CallbackInfo ci) {
        ViewModelConfig.SwingMode mode = ViewModelConfig.get().swingMode;
        if (mode == ViewModelConfig.SwingMode.DEFAULT) return;
        ci.cancel();
        int side = arm == HumanoidArm.RIGHT ? 1 : -1;
        float pi = (float) Math.PI;
        float arc = Mth.sin(Mth.sqrt(attack) * pi);
        // if/else, not an enum switch: a switch map would be a synthetic class in the mixin package.
        if (mode == ViewModelConfig.SwingMode.SMOOTH) {
            float e = attack * attack * (3 - 2 * attack);
            float f = Mth.sin(e * e * pi);
            float g = Mth.sin(Mth.sqrt(e) * pi);
            XClientViewModel.rot(pose, Axis.YP.rotationDegrees(side * (45.0F + f * -20.0F)));
            XClientViewModel.rot(pose, Axis.ZP.rotationDegrees(side * g * -20.0F));
            XClientViewModel.rot(pose, Axis.XP.rotationDegrees(g * -80.0F));
            XClientViewModel.rot(pose, Axis.YP.rotationDegrees(side * -45.0F));
        } else if (mode == ViewModelConfig.SwingMode.STAB) {
            pose.translate(0.0F, 0.0F, -0.45F * arc);
            XClientViewModel.rot(pose, Axis.XP.rotationDegrees(arc * -15.0F));
        } else if (mode == ViewModelConfig.SwingMode.CHOP) {
            XClientViewModel.rot(pose, Axis.YP.rotationDegrees(side * 45.0F));
            XClientViewModel.rot(pose, Axis.XP.rotationDegrees(arc * -110.0F));
            XClientViewModel.rot(pose, Axis.YP.rotationDegrees(side * -45.0F));
        } else if (mode == ViewModelConfig.SwingMode.SPIN) {
            XClientViewModel.rot(pose, Axis.ZP.rotationDegrees(side * -360.0F * attack));
        } else if (mode == ViewModelConfig.SwingMode.SLIDE) {
            pose.translate(side * -0.35F * arc, 0.0F, 0.0F);
            XClientViewModel.rot(pose, Axis.YP.rotationDegrees(side * arc * -40.0F));
        }
    }

    /** 1.8 had no attack-cooldown dip after each hit. */
    @Redirect(method = "tick", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/client/player/LocalPlayer;getItemSwapScale(F)F"))
    private float xcvm$noCooldownDip(LocalPlayer player, float partial) {
        return ViewModelConfig.get().oldAnimations ? 1.0F : player.getItemSwapScale(partial);
    }

    /** Swap the shown item instantly and keep both hands fully raised. */
    @Inject(method = "tick", at = @At("TAIL"))
    private void xcvm$noEquip(CallbackInfo ci) {
        LocalPlayer player = minecraft.player;
        if (player == null || !ViewModelConfig.get().disableEquipAnimation) return;
        mainHandItem = player.getMainHandItem();
        offHandItem = player.getOffhandItem();
        mainHandHeight = oMainHandHeight = 1.0F;
        offHandHeight = oOffHandHeight = 1.0F;
    }
}
