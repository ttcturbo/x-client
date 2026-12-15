package com.xclientviewmodel.mixin;

import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.math.Axis;
import com.xclientviewmodel.ViewModelConfig;
import com.xclientviewmodel.XClientViewModel;
import net.fabricmc.loader.api.FabricLoader;
import net.minecraft.client.renderer.FirstPersonHandsAndItemsRenderer;
import net.minecraft.client.renderer.SubmitNodeCollector;
import net.minecraft.client.renderer.item.ItemStackRenderState;
import net.minecraft.client.resources.model.cuboid.ItemTransform;
import org.joml.Matrix4f;
import org.joml.Quaternionf;
import org.joml.Vector3f;
import java.util.function.Consumer;
import net.minecraft.client.renderer.entity.state.AvatarRenderState;
import net.minecraft.client.renderer.state.level.FirstPersonHandsAndItemsRenderState;
import net.minecraft.client.renderer.state.level.PlayerRenderState;
import net.minecraft.tags.ItemTags;
import net.minecraft.util.Mth;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.entity.HumanoidArm;
import net.minecraft.world.item.BlockItem;
import net.minecraft.world.item.CrossbowItem;
import net.minecraft.world.item.ItemUseAnimation;
import net.minecraft.world.item.Items;
import net.minecraft.world.item.ItemStack;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.Redirect;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * Minecraft 26.3: first-person hands moved to FirstPersonHandsAndItemsRenderer and read the player from render
 * states. The equip / cooldown parts live in FirstPersonHandsAndItemsMixin.
 */
@Mixin(FirstPersonHandsAndItemsRenderer.class)
public abstract class ItemInHandRendererMixin {

    @Shadow
    private void submitArmWithItem(PlayerRenderState player, FirstPersonHandsAndItemsRenderState hands, float frameInterp, float xRot, InteractionHand hand,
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
    private void xcvm$head(PlayerRenderState player, FirstPersonHandsAndItemsRenderState hands, float frameInterp, float xRot, InteractionHand hand,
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
            submitArmWithItem(player, hands, frameInterp, xRot, hand, a, stack, inverseArmHeight, pose, collector, light);
        } finally {
            xcvm$reentry = false;
        }
        ci.cancel();
    }

    /** Position moves the whole hand in screen space, before vanilla places it. */
    @Inject(method = "submitArmWithItem", at = @At(value = "INVOKE",
            target = "Lcom/mojang/blaze3d/vertex/PoseStack;pushPose()V", shift = At.Shift.AFTER, ordinal = 0))
    private void xcvm$position(PlayerRenderState player, FirstPersonHandsAndItemsRenderState hands, float frameInterp, float xRot, InteractionHand hand,
            float attack, ItemStack stack, float inverseArmHeight, PoseStack pose, SubmitNodeCollector collector,
            int light, CallbackInfo ci) {
        // the settings are for held items: an empty hand stays where vanilla puts it
        if (stack.isEmpty() || xcvm$vanillaPose(player, hands, hand, stack)) return;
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
    private static boolean xcvm$vanillaPose(PlayerRenderState player, FirstPersonHandsAndItemsRenderState hands,
            InteractionHand hand, ItemStack stack) {
        if (stack.is(Items.CROSSBOW) && CrossbowItem.isCharged(stack)) return true;
        AvatarRenderState av = player.avatarRenderState;
        return av.isUsingItem && av.useItemHand == hand && hands.useItemRemainingTicks > 0
                && stack.getUseAnimation() != ItemUseAnimation.NONE;
    }

    /** Items vanilla already holds at their own angle: the rotation settings would turn them sideways. */
    @Unique
    private static boolean xcvm$ownAngle(ItemStack stack) {
        return stack.is(Items.CROSSBOW) || stack.is(Items.TRIDENT) || stack.is(Items.SHIELD);
    }

    /** Rotation and scale turn the item about its own grip, right before it is drawn. */
    @Inject(method = "submitArmWithItem", at = {
            @At(value = "INVOKE", target = "Lnet/minecraft/client/renderer/FirstPersonHandsAndItemsRenderer;renderPlayerArm(Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/SubmitNodeCollector;IFFLnet/minecraft/world/entity/HumanoidArm;Lnet/minecraft/client/renderer/state/level/PlayerRenderState;)V")
    })
    private void xcvm$rotateScale(PlayerRenderState player, FirstPersonHandsAndItemsRenderState hands, float frameInterp, float xRot, InteractionHand hand,
            float attack, ItemStack stack, float inverseArmHeight, PoseStack pose, SubmitNodeCollector collector,
            int light, CallbackInfo ci) {
        if (stack.isEmpty() || xcvm$vanillaPose(player, hands, hand, stack)) return;
        ViewModelConfig cfg = ViewModelConfig.get();
        ViewModelConfig.Hand h = cfg.hand(hand == InteractionHand.MAIN_HAND);
        int side = xcvm$side(player, hand);
        float w = xcvm$strength(hand);
        if (w <= 0) return;
        if (cfg.idleSwordPose && xcvm$rawAttack == 0 && !player.avatarRenderState.isUsingItem && stack.is(ItemTags.SWORDS)) {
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
    @Redirect(method = "submitArmWithItem", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/renderer/FirstPersonHandsAndItemsRenderer;renderPlayerArm(Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/SubmitNodeCollector;IFFLnet/minecraft/world/entity/HumanoidArm;Lnet/minecraft/client/renderer/state/level/PlayerRenderState;)V"))
    private void xcvm$emptyHand(FirstPersonHandsAndItemsRenderer self, PoseStack pose, SubmitNodeCollector collector,
            int light, float inverseArmHeight, float attack, HumanoidArm arm, PlayerRenderState player) {
        if (!ViewModelConfig.get().showHands) {
            renderPlayerArm(pose, collector, light, inverseArmHeight, attack, arm, player);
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
        renderPlayerArm(pose, collector, light, 0.0F, 0.0F, arm, player);
    }

    /** GreyLine draws the hands itself (with per-item grips) and follows our Show Hands toggle. */
    @Unique private static final boolean XCVM$GREYLINE = FabricLoader.getInstance().isModLoaded("greyline");

    /** Items held round their middle rather than by one end. */
    @Unique
    private static boolean xcvm$heldMiddle(ItemStack stack) {
        return stack.is(Items.BOW) || stack.is(Items.CROSSBOW) || stack.is(Items.TRIDENT) || stack.is(Items.TOTEM_OF_UNDYING);
    }

    /**
     * Where the fist closes on the held item, in the space the item is drawn in, or null when the item has no model
     * points. visitExtents already runs every layer's display transform over its points (special models like the
     * shield, banners and heads included), so they are used as they come.
     */
    @Unique
    private static float[] xcvm$grip(ItemStackRenderState st, ItemStack stack, int side) {
        try {
            java.util.ArrayList<Vector3f> pts = new java.util.ArrayList<>();
            Consumer<org.joml.Vector3fc> take = v -> pts.add(new Vector3f(v));
            st.visitExtents(take);
            if (pts.isEmpty()) return null;
            float minY = Float.MAX_VALUE, minX = Float.MAX_VALUE, maxX = -Float.MAX_VALUE;
            float maxY = -Float.MAX_VALUE, minZ = Float.MAX_VALUE, maxZ = -Float.MAX_VALUE;
            for (Vector3f p : pts) {
                minY = Math.min(minY, p.y);
                maxY = Math.max(maxY, p.y);
                minX = Math.min(minX, p.x);
                maxX = Math.max(maxX, p.x);
                minZ = Math.min(minZ, p.z);
                maxZ = Math.max(maxZ, p.z);
            }
            float cx = (minX + maxX) / 2, cy = (minY + maxY) / 2, cz = (minZ + maxZ) / 2;
            // the shield's handle is in the middle of its back, the side facing you
            if (stack.is(Items.SHIELD)) return new float[] {cx, cy, maxZ - 0.02F};
            if (xcvm$heldMiddle(stack)) return new float[] {cx, cy, cz};
            float sx = 0, sz = 0;
            int n = 0;
            for (Vector3f p : pts) {
                if (p.y <= minY + 0.05F) {
                    sx += p.x;
                    sz += p.z;
                    n++;
                }
            }
            float gx = sx / n, gz = sz / n;
            // a flat item (a sprite turned side on) is gripped from the outside; a solid one from underneath
            boolean thin = maxX - minX < 0.12F;
            if (thin) return new float[] {gx + side * 0.15F, minY + 0.07F, gz + 0.21F};
            return new float[] {gx, minY + 0.04F, gz + 0.09F};
        } catch (Throwable e) {
            return null;
        }
    }

    /**
     * Everything that happens to the held item right before it is drawn: the hand's rotation and scale, the Show
     * Hands fist, then the item-only settings. Done in one place so the order is fixed.
     */
    @Inject(method = "submitArmWithItem", at = @At(value = "INVOKE", target = "Lnet/minecraft/client/renderer/item/ItemStackRenderState;submit(Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/SubmitNodeCollector;III)V"))
    private void xcvm$showHand(PlayerRenderState player, FirstPersonHandsAndItemsRenderState hands, float frameInterp, float xRot, InteractionHand hand,
            float attack, ItemStack stack, float inverseArmHeight, PoseStack pose, SubmitNodeCollector collector,
            int light, CallbackInfo ci) {
        if (stack.isEmpty() || xcvm$vanillaPose(player, hands, hand, stack)) return;
        xcvm$rotateScale(player, hands, frameInterp, xRot, hand, attack, stack, inverseArmHeight, pose, collector, light, ci);
        int side = xcvm$side(player, hand);
        boolean ownAngle = xcvm$ownAngle(stack);
        boolean bow = stack.is(Items.BOW);
        ViewModelConfig cfg = ViewModelConfig.get();
        ItemStackRenderState st = hand == InteractionHand.MAIN_HAND ? hands.mainHandRenderState : hands.offHandRenderState;
        float[] fist = xcvm$grip(st, stack, side);
        if (fist == null) {
            if (ownAngle || xcvm$heldMiddle(stack)) fist = new float[] {side * 0.07F, 0.2F, 0.07F};
            else fist = stack.getItem() instanceof BlockItem ? new float[] {0.0F, -0.16F, 0.08F} : new float[] {side * 0.22F, -0.18F, 0.12F};
        }
        if (!XCVM$GREYLINE && cfg.showHands && !player.avatarRenderState.isInvisible) {
            pose.pushPose();
            pose.translate(fist[0], fist[1], fist[2]);
            // the arm points straight forward from your body to the fist, untilted
            // renderPlayerArm draws the fist at about (0.72, -0.489, -1.025)
            pose.translate(-side * 0.72F, 0.489F, 1.025F);
            renderPlayerArm(pose, collector, light, 0.0F, 0.0F, side == 1 ? HumanoidArm.RIGHT : HumanoidArm.LEFT, player);
            pose.popPose();
        }
        // the item on its own: moved, turned and sized about the fist, while the fist stays put
        // (only this item's own settings; GreyLine draws its arm after this, so those wait until the item is drawn)
        ViewModelConfig.ItemAdjust ia = cfg.hand(hand == InteractionHand.MAIN_HAND).item(stack);
        float w = xcvm$strength(hand);
        XClientViewModel.dropPending();
        if (w > 0 && ia != null) {
            if (XCVM$GREYLINE) {
                PoseStack local = new PoseStack();
                XClientViewModel.itemAdjust(local, ia, side, w, fist[0], fist[1], fist[2]);
                XClientViewModel.deferItem(pose, local);
            } else {
                XClientViewModel.itemAdjust(pose, ia, side, w, fist[0], fist[1], fist[2]);
            }
        }
        if (ownAngle || bow) {
            // the crossbow, trident or shield goes back to vanilla's angle round the fist; the bow, drawn corner to
            // corner on its picture, stands up straight in it and the crossbow tips up to point ahead
            pose.translate(fist[0], fist[1], fist[2]);
            if (ownAngle) XClientViewModel.unturn(pose, hand == InteractionHand.MAIN_HAND, side);
            if (bow) XClientViewModel.rot(pose, Axis.XP.rotationDegrees(-70.0F));
            if (stack.is(Items.CROSSBOW)) XClientViewModel.rot(pose, Axis.ZP.rotationDegrees(side * -45.0F));
            pose.translate(-fist[0], -fist[1], -fist[2]);
        }
    }

    /** An item-only setting that never reached its item must not land on something else. */
    @Inject(method = "submitArmWithItem", at = @At("TAIL"))
    private void xcvm$dropPending(PlayerRenderState player, FirstPersonHandsAndItemsRenderState hands, float frameInterp, float xRot, InteractionHand hand,
            float attack, ItemStack stack, float inverseArmHeight, PoseStack pose, SubmitNodeCollector collector,
            int light, CallbackInfo ci) {
        XClientViewModel.dropPending();
    }

    @Shadow
    private void renderPlayerArm(PoseStack pose, SubmitNodeCollector collector, int light, float inverseArmHeight,
            float attack, HumanoidArm arm, PlayerRenderState player) {
        throw new AssertionError();
    }

    @Unique
    private static int xcvm$side(PlayerRenderState player, InteractionHand hand) {
        HumanoidArm main = player.avatarRenderState.mainArm;
        HumanoidArm arm = hand == InteractionHand.MAIN_HAND ? main : main.getOpposite();
        return arm == HumanoidArm.RIGHT ? 1 : -1;
    }

    @Inject(method = "applyEatTransform", at = @At("HEAD"), cancellable = true)
    private void xcvm$eat(PoseStack pose, float frameInterp, HumanoidArm arm, float remainingTicks, int useDuration,
            CallbackInfo ci) {
        ViewModelConfig cfg = ViewModelConfig.get();
        if (!cfg.customEatAnimation && !cfg.disableVanillaEat) return;
        ci.cancel();
        if (!cfg.customEatAnimation) return;
        int side = arm == HumanoidArm.RIGHT ? 1 : -1;
        float remaining = remainingTicks - frameInterp + 1.0F;
        float progress = remaining / Math.max(1, useDuration);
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
    private void xcvm$eatSwing(PoseStack pose, float frameInterp, HumanoidArm arm, float remainingTicks,
            int useDuration, CallbackInfo ci) {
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
}
