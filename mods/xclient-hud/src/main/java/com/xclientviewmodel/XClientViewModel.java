package com.xclientviewmodel;

import com.mojang.blaze3d.vertex.PoseStack;
import com.mojang.math.Axis;
import java.util.function.DoubleSupplier;
import net.minecraft.util.Mth;
import org.joml.Matrix3f;
import org.joml.Matrix4f;
import org.joml.Quaternionf;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

/**
 * View Model is part of the X Client HUD mod: a Right Shift menu module (off until the player turns it on),
 * opened from its tile there. There is no key of its own. The package keeps its old name so GreyLine's
 * reflection hooks still find it (the HUD mod "provides" the old xclientviewmodel id).
 */
public final class XClientViewModel {
    public static final Logger LOG = LoggerFactory.getLogger("xclientviewmodel");

    private XClientViewModel() {
    }

    /**
     * How much of the main-hand transform to apply, 0..1. Other mods can set this to fade the settings out while
     * they play their own animation (GreyLine does during its blade inspect).
     */
    public static volatile DoubleSupplier mainHandStrength = () -> 1.0;

    /**
     * Undoes one hand's rotation settings, so an item vanilla holds at its own angle (a bow, a shield) keeps that
     * angle while the arm holding it stays turned. Call it at the fist, right before the item is drawn.
     */
    public static void unturn(PoseStack pose, boolean mainHand, int side) {
        if (ViewModelConfig.get().itemFollowsHand) return;
        ViewModelConfig.Hand h = ViewModelConfig.get().hand(mainHand);
        float w = mainHand ? Mth.clamp((float) mainHandStrength.getAsDouble(), 0.0F, 1.0F) : 1.0F;
        if (h.roll != 0) rot(pose, Axis.ZP.rotationDegrees(-w * h.roll * side));
        if (h.yaw != 0) rot(pose, Axis.YP.rotationDegrees(-w * h.yaw * side));
        if (h.pitch != 0) rot(pose, Axis.XP.rotationDegrees(-w * h.pitch));
    }

    /**
     * One item's own settings (from ViewModelConfig.Hand.item), moved, turned and sized about the fist at strength w.
     * Only the item gets this: the fist and arm are drawn without it.
     */
    public static void itemAdjust(PoseStack pose, ViewModelConfig.ItemAdjust a, int side, float w, float fx, float fy, float fz) {
        pose.translate(w * a.x * side, w * a.y, w * a.z);
        pose.translate(fx, fy, fz);
        if (a.pitch != 0) rot(pose, Axis.XP.rotationDegrees(w * a.pitch));
        if (a.yaw != 0) rot(pose, Axis.YP.rotationDegrees(w * a.yaw * side));
        if (a.roll != 0) rot(pose, Axis.ZP.rotationDegrees(w * a.roll * side));
        if (a.scale != 1.0F) {
            float s = 1.0F + (a.scale - 1.0F) * w;
            pose.scale(s, s, s);
        }
        pose.translate(-fx, -fy, -fz);
    }

    // GreyLine draws the arm from the item's own transform, right as the item is drawn, so an item-only setting put
    // on the pose first would carry the arm too. Instead it is kept here and put on just before the item itself.
    private static final Matrix4f PENDING = new Matrix4f();
    private static final Matrix3f PENDING_N = new Matrix3f();
    private static boolean pending;

    /** Holds an item-only setting (built on its own pose stack) until applyPending, at the current spot of pose. */
    public static void deferItem(PoseStack pose, PoseStack local) {
        Matrix4f p = new Matrix4f(pose.last().pose());
        Matrix3f pn = new Matrix3f(pose.last().normal());
        // P * I * P^-1, so adding it in front later gives the same result as adding I here
        PENDING.set(p).mul(local.last().pose()).mul(p.invert(new Matrix4f()));
        PENDING_N.set(pn).mul(local.last().normal()).mul(pn.invert(new Matrix3f()));
        pending = true;
    }

    /** Right before the held item is drawn: puts the held item-only setting on the item, once. */
    public static void applyPending(PoseStack pose) {
        if (!pending) return;
        pending = false;
        pose.last().pose().mulLocal(PENDING);
        pose.last().normal().mulLocal(PENDING_N);
    }

    public static void dropPending() {
        pending = false;
    }

    /**
     * Rotate the pose. Minecraft 26.2 has PoseStack.mulPose(Quaternionfc) and 26.3 renamed it to rotate;
     * mulPose(Matrix4fc) exists in both, so this works on either.
     */
    public static void rot(PoseStack pose, Quaternionf q) {
        pose.mulPose(new Matrix4f().rotation(q));
    }
}
